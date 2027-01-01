//! Drawing sheets (ADR-0041): recognised among the non-text pages, labelled with their
//! sheet number (`3/7`, `Sheet 3 of 7`), and described for the text files by their figure
//! numbers, a legend of the reference signs on them (numerals matched to the terms the
//! description gives them: `12 first detection unit`) and their other words. Pure
//! functions over OCR words and paragraph texts.

use crate::pipeline::ocr::{Line, PageText};
use std::collections::{HashMap, HashSet};

/// What the text files say about a drawing sheet.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Sheet {
    /// Sheet number and count (`3/7`), as printed or filled from the sequence.
    pub label: Option<(u32, u32)>,
    /// Figure labels in reading order: `FIG. 3`, `FIG. 4A`.
    pub figures: Vec<String>,
    /// Reference numerals on the sheet, in reading order, without repeats.
    pub numerals: Vec<String>,
    /// The numerals with the term the description gives them (filled by `legend`).
    pub legend: Vec<(String, String)>,
    /// Other words (labels in boxes, axis titles), in reading order.
    pub words: Vec<String>,
    /// With several figures on the sheet, its numerals and words by figure (each to the
    /// figure label nearest below it, else the nearest one).
    pub parts: Vec<Part>,
}

/// One figure of a sheet with several.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Part {
    pub figure: String,
    pub numerals: Vec<String>,
    pub words: Vec<String>,
}

/// Headings naming the figure chosen for the abstract: TW `【指定代表圖】`, JP `【選択図】`,
/// KR `대표도`, and English.
const REPRESENTATIVE: [&str; 6] = [
    "代表圖",
    "代表图",
    "代表図",
    "選択図",
    "대표도",
    "representative drawing",
];

/// Most words a reference-sign term may have (`first detection unit`).
const TERM_WORDS: usize = 4;

/// A page with little running text that is still no drawing sheet (layout-model trial,
/// ADR-0128): a table under its heading (`Tabelle 3` over a table of chemical structures,
/// EP 0 000 017 A1) or a list of reference signs (`10 Vorrichtung`, `12 housing`; or its
/// heading), when no figure label is on it. A label under a heading naming the figure chosen
/// for the abstract (`【指定代表圖】` over `圖2`: TW I611548 B's abstract page, read in Chinese,
/// had become a drawing sheet) is not the page's own.
pub fn text_like(lines: &[Line]) -> bool {
    if has_figure_line(lines) {
        return false;
    }
    let texts: Vec<String> = lines.iter().map(Line::text).collect();
    let table = texts.iter().any(|t| {
        let mut w = t.split_whitespace();
        let (first, second) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
        ["table", "tabelle", "tableau"].contains(&first.to_lowercase().as_str())
            && second
                .trim_end_matches([':', '.'])
                .chars()
                .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
            && !second.is_empty()
    });
    let heading = texts.iter().any(|t| {
        let l = t.to_lowercase();
        [
            "reference signs",
            "list of reference",
            "bezugszeichenliste",
            "bezugszeichen",
            "liste des références",
            "liste des repères",
        ]
        .iter()
        .any(|h| l.trim_start().starts_with(h))
            // US grants' second page, short: `(56) References Cited` (US 12 304 039 B2); the
            // last page of a German description, `Zitate enthalten in der Beschreibung`
            // (DE 10 2023 124 586 A1), of a German or French European one.
            || [
                "references cited",
                "enthalten in der beschreibung",
                "in der beschreibung aufgef",
                "citées dans la description",
                // `Es folgen 8 Seiten Zeichnungen` ends the text (DE 20 2023 000 093 U1).
                "seiten zeichnungen",
                "seite zeichnungen",
            ]
            .iter()
            .any(|h| l.contains(h))
    });
    // `12 housing`, `12a Gehäuse`: a reference numeral and words, the numerals in one column
    // (a block diagram labels its boxes the same way, but scattered: EP 0 450 952 B1).
    let starts: Vec<f32> = lines
        .iter()
        .zip(&texts)
        .filter(|(_, t)| {
            let mut w = t.split_whitespace();
            let first = w.next().unwrap_or("");
            let digits = first.chars().take_while(char::is_ascii_digit).count();
            (1..=4).contains(&digits)
                && first.len() <= digits + 2
                && w.next()
                    .is_some_and(|x| x.chars().filter(|c| c.is_alphabetic()).count() >= 3)
        })
        .filter_map(|(l, _)| l.words.first().map(|w| w.x0 / (w.y1 - w.y0).max(1.0)))
        .collect();
    let listed = starts.len();
    let mut xs = starts;
    xs.sort_by(f32::total_cmp);
    let median = xs.get(xs.len() / 2).copied().unwrap_or(0.0);
    // Starts within two line heights of the median start.
    let column = xs.iter().filter(|&&x| (x - median).abs() <= 2.0).count();
    let list = listed >= 8 && 2 * listed >= texts.len() && 10 * column >= 7 * listed;
    // Paragraph numbers at line starts: a description page of a few short paragraphs between
    // formulas or tables set as pictures (JP 7 443 652 B2: three pages, paragraphs 69–79 lost).
    let paragraphs = texts
        .iter()
        .filter(|t| super::numbering::label(t).is_some_and(|(_, width)| width >= 4))
        .count();
    let numbered = paragraphs >= 2;
    table || heading || list || numbered || line_numbered(lines) || sequence_listing(lines)
}

/// A page of a sequence listing (ST.25/ST.26): amino acids in three-letter codes (`Ser Thr
/// Lys Pro`, numbered every five), nucleotide runs (`acgtacgtac`) or the listing's tags
/// (`<210>`, `<400>`). Its position numbers passed for reference numerals (EP 3 242 684 B1:
/// 50 pages of antibody sequences read as drawing sheets).
fn sequence_listing(lines: &[Line]) -> bool {
    const AMINO: [&str; 20] = [
        "ala", "arg", "asn", "asp", "cys", "gln", "glu", "gly", "his", "ile", "leu", "lys", "met",
        "phe", "pro", "ser", "thr", "trp", "tyr", "val",
    ];
    let words: Vec<&str> = lines
        .iter()
        .flat_map(|l| l.words.iter().map(|w| w.text.as_str()))
        .collect();
    let amino = words
        .iter()
        .filter(|w| AMINO.contains(&w.to_lowercase().as_str()))
        .count();
    let bases = words
        .iter()
        .filter(|w| w.len() >= 10 && w.chars().all(|c| "acgtunACGTUN".contains(c)))
        .count();
    let tags = words
        .iter()
        .filter(|w| {
            let t = w.trim_start_matches('\\');
            t.len() == 5
                && t.starts_with('<')
                && t.ends_with('>')
                && t[1..4].chars().all(|c| c.is_ascii_digit())
        })
        .count();
    (amino >= 20 && 10 * amino >= 3 * words.len()) || bases >= 5 || tags >= 3
}

/// The line numbers of an EP description page in its margin (`5`, `10`, `15` … `55`, each
/// alone on its line, one above the other): no drawing sheet has them, while a description
/// page whose table or sequence listing is an image has little text of its own and its
/// margin numbers pass for reference numerals (EP 3 242 684 B1: a gene table as an image, read
/// as `[[drawing sheet 1/72]]`). Six numbers or more, steps of five down one column; a
/// flowchart's step numbers go in tens or stand apart.
pub fn line_numbered(lines: &[Line]) -> bool {
    !margin_numbers(lines).is_empty()
}

/// The words of `line_numbered`'s run of margin line numbers, by their position (x0, y0 as
/// bits); empty if there is none.
pub fn margin_numbers(lines: &[Line]) -> Vec<(u32, u32)> {
    let mut marks: Vec<(f32, f32, u32)> = lines
        .iter()
        .filter_map(|l| match &l.words[..] {
            [w] => w
                .text
                .parse::<u32>()
                .ok()
                .filter(|n| n % 5 == 0 && (5..=95).contains(n))
                .map(|n| (w.y0, w.x0, n)),
            _ => None,
        })
        .collect();
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The longest run of consecutive steps of five, top to bottom, in one column.
    let (mut best, mut best_end, mut run) = (0, 0, 0);
    for i in 0..marks.len() {
        run = match i.checked_sub(1).map(|j| marks[j]) {
            Some(p) if marks[i].2 == p.2 + 5 && (marks[i].1 - p.1).abs() < 60.0 => run + 1,
            _ => 1,
        };
        if run > best {
            (best, best_end) = (run, i);
        }
    }
    if best < 6 {
        return Vec::new();
    }
    marks[best_end + 1 - best..=best_end]
        .iter()
        .map(|m| (m.1.to_bits(), m.0.to_bits()))
        .collect()
}

/// The sheet as read from the words of a non-text page; `None` if it doesn't look like a
/// drawing sheet (no sheet label, no figure label and fewer than 2 numerals).
pub fn sheet(lines: &[Line]) -> Option<Sheet> {
    let abstract_page = !has_figure_line(lines) && lines.iter().any(figure_line);
    if text_like(lines) || super::inid::front_page(lines) || office_form(lines) || abstract_page {
        return None;
    }
    let s = sheet_of(lines);
    // A German header is enough: on some sheets OCR reads none of the handwritten signs.
    let numerals = s.numerals.iter().filter(|n| is_numeral(n)).count();
    let shown = s.label.is_some() || !s.figures.is_empty() || numerals >= 2;
    (shown || lines.iter().any(german_header)).then_some(s)
}

/// The sheet as read from a page known to be a drawing sheet (a file wrapper's drawings
/// document, `-DRAW-`), however much text it carries: a block diagram or flowchart whose
/// boxes are full sentences passes for a text page (owner, EP 25927573 sheets 2 and 5).
pub fn sheet_anyway(lines: &[Line]) -> Sheet {
    sheet_of(lines)
}

fn sheet_of(lines: &[Line]) -> Sheet {
    let tokens: Vec<&str> = lines
        .iter()
        .flat_map(|l| l.words.iter().map(|w| w.text.as_str()))
        .collect();
    let boxes: Vec<[f32; 4]> = lines
        .iter()
        .flat_map(|l| l.words.iter().map(|w| [w.x0, w.y0, w.x1, w.y1]))
        .collect();
    // Each figure label and where it is.
    let mut placed: Vec<(String, [f32; 4])> = Vec::new();
    // A German header counts the sheets itself: no `7/9` read from the drawing.
    let german = lines.iter().find(|l| german_header(l));
    let label = sheet_label(&tokens).filter(|_| german.is_none());
    let mut s = Sheet {
        label: label.as_ref().map(|(n, m, _)| (*n, *m)),
        ..Default::default()
    };
    // Token positions used by the label and the figure labels.
    let mut used = vec![false; tokens.len()];
    // The line holding the sheet label is the sheet's header (`U.S. Patent Jun. 15, 1999
    // Sheet 2 of 9`), and so are lines level with it (the header read in pieces: `U.S.
    // Patent Apr. 11, 2000`, `Sheet 1 of 11`, `6,049,854`): no reference numerals from them.
    let mut header = vec![false; tokens.len()];
    let span = |l: &Line| {
        let y0 = l.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
        let y1 = l.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
        (y0, y1)
    };
    // The German header has the number, the class and the date below each other beside it.
    let mut band = german.map(|l| {
        let (y0, y1) = span(l);
        (y0, y1 + 3.0 * (y1 - y0))
    });
    if let Some((_, _, at)) = label {
        let first = boxes[at.start];
        if first[3] - first[1] > 1.2 * (first[2] - first[0]) {
            // Up the side of a turned sheet the header is a column, level with every sign.
            for (h, b) in header.iter_mut().zip(&boxes) {
                let middle = (b[0] + b[2]) / 2.0;
                *h = middle >= first[0] && middle <= first[2];
            }
        } else {
            let mut start = 0;
            for l in lines {
                let end = start + l.words.len();
                if (start..end).contains(&at.start) {
                    band = Some(span(l));
                }
                start = end;
            }
        }
        for u in &mut used[at] {
            *u = true;
        }
    }
    if let Some((y0, y1)) = band {
        let mut start = 0;
        for l in lines {
            let end = start + l.words.len();
            let (a, b) = span(l);
            if (a + b) / 2.0 >= y0 && (a + b) / 2.0 <= y1 {
                header[start..end].fill(true);
            }
            start = end;
        }
    }
    // Figure labels, the number on the same line as `FIG.`; cross-references to other
    // sheets apart, kept only if the sheet has no label of its own (an old circuit sheet's
    // own label among its `FROM` and `TO` lines: US 4 041 467).
    let mut pointers: Vec<(String, [f32; 4])> = Vec::new();
    let mut start = 0;
    for l in lines {
        let end = start + l.words.len();
        let mut i = start;
        while i < end {
            // `Fig.` and its number read as two lines, the number just right of it.
            if let Some(k) = number_beside(&tokens, &boxes, i).filter(|k| i + 1 == end && !used[*k])
                && let Some((fig, _)) = figure(&[tokens[i], tokens[k]])
            {
                if !s.figures.contains(&fig) {
                    s.figures.push(fig.clone());
                }
                placed.push((fig, boxes[i]));
                (used[i], used[k]) = (true, true);
                break;
            }
            if let Some((fig, len)) = figure(&tokens[i..end]) {
                // A cross-reference to another sheet (`Detect a first operation → TO FIG.
                // 11(b)`, owner): a `TO`, `FROM` or `SEE` just above the label, overlapping it
                // across, or just left of it on its line (OCR's reading order puts the arrow's
                // words elsewhere): no label of this sheet.
                let fb = boxes[i];
                let h = (fb[3] - fb[1]).max(1.0);
                let pointer = tokens.iter().zip(&boxes).any(|(t, tb)| {
                    // As printed in capitals (`TO`; a drawing's own `connected to` is no
                    // pointer); `T0`, `1O`, `IO`: OCR's misreadings (EP 25927573 sheet 15).
                    let printed = t.trim_matches(|c: char| !c.is_alphanumeric());
                    let w = match printed.replace('0', "O").as_str() {
                        "1O" | "IO" => "TO".to_string(),
                        o => o.to_string(),
                    };
                    let word = ["TO", "FROM", "SEE", "CONT", "CONTINUED"].contains(&w.as_str());
                    // Directly above it, its middle over the label, or just left of it.
                    let middle = (tb[0] + tb[2]) / 2.0;
                    let above = tb[3] <= fb[1] + 0.3 * h
                        && fb[1] - tb[3] < h
                        && middle > fb[0] - h
                        && middle < fb[2] + h;
                    let left = (tb[1] - fb[1]).abs() < 0.6 * h
                        && tb[2] <= fb[0]
                        && fb[0] - tb[2] < 1.5 * h;
                    word && (above || left)
                });
                if pointer {
                    for u in &mut used[i..i + len] {
                        *u = true;
                    }
                    pointers.push((fig, boxes[i]));
                    i += len;
                    continue;
                }
                if !s.figures.contains(&fig) {
                    s.figures.push(fig.clone());
                }
                let b = boxes[i..i + len].iter().fold(boxes[i], |a, b| {
                    [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ]
                });
                placed.push((fig, b));
                for u in &mut used[i..i + len] {
                    *u = true;
                }
                i += len;
                continue;
            }
            i += 1;
        }
        start = end;
    }
    if s.figures.is_empty() {
        for (fig, b) in pointers {
            if !s.figures.contains(&fig) {
                s.figures.push(fig.clone());
            }
            placed.push((fig, b));
        }
    }
    let split = s.figures.len() >= 2;
    if split {
        s.parts = s
            .figures
            .iter()
            .map(|f| Part {
                figure: f.clone(),
                ..Default::default()
            })
            .collect();
    }
    for (k, (t, &u)) in tokens.iter().zip(&used).enumerate() {
        if u {
            continue;
        }
        let t = trim(t);
        let part = if split {
            figure_of(boxes[k], &placed).and_then(|f| s.parts.iter().position(|p| p.figure == f))
        } else {
            None
        };
        if (is_numeral(t) || is_capital_sign(t)) && !header[k] {
            if !s.numerals.iter().any(|n| n == t) {
                s.numerals.push(t.to_string());
            }
            if let Some(p) = part
                && !s.parts[p].numerals.iter().any(|n| n == t)
            {
                s.parts[p].numerals.push(t.to_string());
            }
        } else if !is_numeral(t)
            && !t.to_uppercase().starts_with("FIG")
            && !matches!(t.trim_end_matches('.'), "Abb" | "ABB" | "Abbildung")
            && t.chars().filter(|c| c.is_alphabetic()).count() >= 3
        {
            s.words.push(t.to_string());
            if let Some(p) = part {
                s.parts[p].words.push(t.to_string());
            }
        }
    }
    s
}

/// The figure a word at `b` belongs to: the label nearest below it (patent figures have
/// their label underneath), else the nearest one.
fn figure_of(b: [f32; 4], placed: &[(String, [f32; 4])]) -> Option<String> {
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let centre = |l: &[f32; 4]| ((l[0] + l[2]) / 2.0, (l[1] + l[3]) / 2.0);
    let below = placed
        .iter()
        .filter(|(_, l)| centre(l).1 > cy)
        .min_by(|a, b| {
            let d = |l: &[f32; 4]| {
                let (lx, ly) = centre(l);
                (ly - cy) + 0.5 * (lx - cx).abs()
            };
            d(&a.1).total_cmp(&d(&b.1))
        });
    below
        .or_else(|| {
            placed.iter().min_by(|a, b| {
                let d = |l: &[f32; 4]| {
                    let (lx, ly) = centre(l);
                    (lx - cx).hypot(ly - cy)
                };
                d(&a.1).total_cmp(&d(&b.1))
            })
        })
        .map(|(f, _)| f.clone())
}

/// A token without surrounding punctuation and brackets.
fn trim(t: &str) -> &str {
    t.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
}

/// A reference numeral: 1–4 digits, optionally a lower-case letter and/or a prime
/// (`10`, `110a`, `702'`), not starting with 0.
pub fn is_numeral(t: &str) -> bool {
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    let rest: Vec<char> = t.chars().skip(digits).collect();
    (1..=4).contains(&digits)
        && !t.starts_with('0')
        && match rest[..] {
            [] => true,
            [c] => c.is_ascii_lowercase() || c == '\'',
            [c, '\''] => c.is_ascii_lowercase(),
            _ => false,
        }
}

/// The sheet label and the token range it uses: `3/7` (also `3 / 7`), or `Sheet 3 of 7`.
/// The first one in reading order (an edrex header `1/3 → 2/3` names the current sheet
/// first).
fn sheet_label(tokens: &[&str]) -> Option<(u32, u32, std::ops::Range<usize>)> {
    let found = sheet_label_any(tokens)?;
    // CN headers number each section's pages: `说明书 1/4 页` (description, page 1 of 4) is
    // no sheet label; only the drawings section's `说明书附图 1/1 页` is.
    let paged = tokens.get(found.2.end).is_some_and(|t| t.starts_with('页'));
    if paged && !tokens.concat().contains("附图") {
        return None;
    }
    Some(found)
}

fn sheet_label_any(tokens: &[&str]) -> Option<(u32, u32, std::ops::Range<usize>)> {
    let number = |t: &str| -> Option<u32> {
        let n: u32 = trim(t).parse().ok()?;
        (1..=999).contains(&n).then_some(n)
    };
    let valid = |n: u32, m: u32| n <= m && m <= 999;
    for i in 0..tokens.len() {
        let t = trim(tokens[i]);
        if let Some((a, b)) = t.split_once('/')
            && let (Some(n), Some(m)) = (number(a), number(b))
            && valid(n, m)
            && a.chars().all(|c| c.is_ascii_digit())
            // No sheet count written with a leading zero: `G06N 3/08` is a patent class.
            && !trim(b).starts_with('0')
            && !(i > 0 && (patent_class(&tokens[..i]) || print_number(tokens[i - 1], a)))
        {
            return Some((n, m, i..i + 1));
        }
        if i + 2 < tokens.len()
            && tokens[i + 1] == "/"
            && let (Some(n), Some(m)) = (number(tokens[i]), number(tokens[i + 2]))
            && valid(n, m)
        {
            return Some((n, m, i..i + 3));
        }
        if t.eq_ignore_ascii_case("sheet")
            && i + 3 < tokens.len()
            && tokens[i + 2].eq_ignore_ascii_case("of")
            && let (Some(n), Some(m)) = (number(tokens[i + 1]), number(tokens[i + 3]))
            && valid(n, m)
        {
            return Some((n, m, i..i + 4));
        }
    }
    None
}

/// The print number at the foot of German publications, `508 025/761`.
fn print_number(before: &str, half: &str) -> bool {
    [before, half]
        .iter()
        .all(|t| t.len() == 3 && t.bytes().all(|c| c.is_ascii_digit()))
}

/// Whether the words end in the first half of a patent class (`G06F`, read `GO6F`, or `G 06 F`):
/// the header of German drawing sheets has the publication's (`Int. Cl.⁶: G 06 F 17/17`,
/// DE 44 44 583 A1: every sheet was 17 of 17).
fn patent_class(before: &[&str]) -> bool {
    let end = before[before.len().saturating_sub(3)..].concat();
    matches!(end.as_bytes(), [.., b'A'..=b'H', a, b, b'A'..=b'Z']
        if [a, b].iter().all(|c| c.is_ascii_digit() || **c == b'O'))
}

/// A figure label at the start of `tokens` and how many tokens it takes: `FIG. 3`,
/// `Fig 3A`, `FIG.3`, `FIGS. 4`.
pub fn figure(tokens: &[&str]) -> Option<(String, usize)> {
    let first = tokens.first()?;
    // Japanese `【図９】`, Korean `【도면 3】`/`도면3`, Chinese `图3`, `圖3` (full-width digits
    // folded), written `FIG. 9` like the others.
    let cjk = first.trim_start_matches(['【', '[']);
    if let Some(rest) = ["図", "도면", "图", "圖"]
        .iter()
        .find_map(|p| cjk.strip_prefix(p))
        .map(|r| r.trim_start())
    {
        let n: String = rest
            .trim_end_matches(['】', ']'])
            .chars()
            .map(|c| match c {
                '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap_or(c),
                c => c,
            })
            .collect();
        let digits = n.chars().take_while(char::is_ascii_digit).count();
        // After the number only a letter or two (`3A`), never prose (`图1所示`).
        let suffix = &n[digits..];
        if (1..=3).contains(&digits)
            && suffix.len() <= 2
            && suffix.chars().all(|c| c.is_ascii_alphanumeric())
        {
            return Some((format!("FIG. {n}"), 1));
        }
    }
    // Also written out (`Figure 1`, `FIGURE 1`, German `Figur 24`), as German `Abb. 6`, in
    // brackets (`[Fig. 1]`) and with a dash (`Fig-1`).
    let upper = first.trim_start_matches('[').to_uppercase();
    let rest = FIG_WORDS
        .iter()
        .find_map(|p| upper.strip_prefix(p))
        .or_else(|| damaged_fig(&upper))?;
    let rest = rest.trim_start_matches(['.', ' ', '-']);
    // The same part of the token as printed (`FIG.10(b)`, `FIG.4d`: case kept, owner).
    let rest = first
        .get(first.len().saturating_sub(rest.len())..)
        .filter(|r| r.eq_ignore_ascii_case(rest))
        .unwrap_or(rest);
    // The number as printed: digits, then up to three letters and digits starting with a
    // letter (`3A`, `4d`, Apple's `3Q2`), case kept (owner).
    let number = |t: &str| -> Option<String> {
        // A suffix in parentheses, kept as printed (`10(a)`, `3(ii)`: owner); OCR's cent
        // sign for `c` (`12(¢)`) repaired.
        let fixed = t.replace("(¢)", "(c)");
        let bare = fixed.trim_end_matches(['.', ',', ':', ']']);
        if let Some(open) = bare.find('(') {
            let (n, suffix) = bare.split_at(open);
            let inner = suffix.strip_prefix('(')?.strip_suffix(')')?;
            let ok = (1..=3).contains(&n.len())
                && n.chars().all(|c| c.is_ascii_digit())
                && (1..=4).contains(&inner.chars().count())
                && inner.chars().all(|c| c.is_ascii_alphanumeric());
            return ok.then(|| bare.to_string());
        }
        let t = t.trim_end_matches(['.', ',', ':', ')', ']']);
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        let suffix = &t[digits..];
        let ok = (1..=3).contains(&digits)
            && suffix.chars().count() <= 3
            && suffix.chars().all(|c| c.is_ascii_alphanumeric())
            && suffix
                .chars()
                .next()
                .is_none_or(|c| c.is_ascii_alphabetic());
        ok.then(|| t.to_string())
    };
    // `FIG. 10 (a)`: the parenthesised suffix as a token of its own.
    let joined = |n: String, used: usize| -> (String, usize) {
        match tokens
            .get(used)
            .map(|t| t.trim_end_matches(['.', ',', ':']))
        {
            Some(t)
                if !n.contains('(')
                    && n.chars().all(|c| c.is_ascii_digit())
                    && t.starts_with('(')
                    && t.ends_with(')')
                    && (3..=6).contains(&t.chars().count())
                    && t[1..t.len() - 1].chars().all(|c| c.is_ascii_alphanumeric()) =>
            {
                (format!("FIG. {n}{t}"), used + 1)
            }
            _ => (format!("FIG. {n}"), used),
        }
    };
    if !rest.is_empty() {
        return number(rest).map(|n| joined(n, 1));
    }
    number(tokens.get(1)?).map(|n| joined(n, 2))
}

/// Figure labels whose letters OCR read as digits (`A` as `4`, `B` as `8`: Apple's italic
/// `FIG. 6AA` came out as `FIG. 644`), repaired from the document's other labels (owner):
/// when more than half the labels have a small base number (≤ 20), a label with a larger one that starts
/// with a base the document uses with letter suffixes (`6B`, `6C` …) has the digits after
/// that base read as letters, as has one of three digits in any document (`158` beside `15A`),
/// but not beside a figure one or two off. Returns the repaired label for each input.
pub fn repair_figure_letters(labels: &[String]) -> Vec<String> {
    let split = |l: &str| -> Option<(String, String)> {
        let n = l.strip_prefix("FIG. ")?;
        let d = n.chars().take_while(char::is_ascii_digit).count();
        Some((n[..d].to_string(), n[d..].to_string()))
    };
    let parts: Vec<Option<(String, String)>> = labels.iter().map(|l| split(l)).collect();
    let bases: Vec<u32> = parts
        .iter()
        .flatten()
        .filter_map(|(b, _)| b.parse().ok())
        .collect();
    let small = bases.iter().filter(|&&b| b <= 20).count();
    // Bases the document uses with a letter (`6B`): the anchors of the repair.
    let lettered: std::collections::HashSet<String> = parts
        .iter()
        .flatten()
        .filter(|(b, s)| !s.is_empty() && b.parse::<u32>().is_ok_and(|n| n <= 20))
        .map(|(b, _)| b.clone())
        .collect();
    labels
        .iter()
        .zip(&parts)
        .enumerate()
        .map(|(i, (l, p))| {
            let Some((b, s)) = p else { return l.clone() };
            // A number beside its neighbours is one: `28` after 27, not beside `2A`.
            let beside = parts[i.saturating_sub(3)..labels.len().min(i + 4)]
                .iter()
                .flatten()
                .filter_map(|(b, _)| b.parse::<u32>().ok());
            let in_a_run = b
                .parse::<u32>()
                .is_ok_and(|n| beside.into_iter().any(|m| (1..=2).contains(&m.abs_diff(n))));
            if in_a_run
                || bases.len() < 4
                || (small * 2 <= bases.len() && b.len() < 3)
                || b.parse::<u32>().is_ok_and(|n| n <= 20)
            {
                return l.clone();
            }
            // The longest prefix of the digits that is a lettered base, the rest as letters.
            for cut in (1..b.len()).rev() {
                let (base, extra) = b.split_at(cut);
                if !lettered.contains(base) {
                    continue;
                }
                let letters: Option<String> = extra
                    .chars()
                    .map(|c| match c {
                        '4' => Some('A'),
                        '8' => Some('B'),
                        _ => None,
                    })
                    .collect();
                if let Some(letters) = letters {
                    let suffix = format!("{letters}{s}");
                    if suffix.chars().count() <= 3 {
                        return format!("FIG. {base}{suffix}");
                    }
                }
            }
            l.clone()
        })
        .collect()
}

/// How a figure label starts in Latin script, the longer forms first.
const FIG_WORDS: [&str; 6] = ["FIGURE", "FIGUR", "FIGS", "FIG", "ABBILDUNG", "ABB"];

/// Whether a word is or starts a figure label (`FIG.`, `Figure`, `FIG.4d`, `FI1G.9A`).
pub fn fig_word(t: &str) -> bool {
    let t = t.trim_start_matches('[').to_uppercase();
    FIG_WORDS.iter().any(|w| t.starts_with(w)) || damaged_fig(&t).is_some()
}

/// Right of a lone `Fig.` (token `i`), level with it and no further than two and a half times its
/// height, the token that is its number.
fn number_beside(tokens: &[&str], boxes: &[[f32; 4]], i: usize) -> Option<usize> {
    let word = tokens[i].trim_end_matches('.').to_uppercase();
    if word == "FIGS" || !FIG_WORDS.contains(&word.as_str()) {
        return None;
    }
    let b = boxes[i];
    let h = b[3] - b[1];
    (0..tokens.len()).find(|&k| {
        let n = boxes[k];
        let middle = (n[1] + n[3]) / 2.0;
        k != i
            && middle > b[1]
            && middle < b[3]
            && n[0] >= b[2]
            && n[0] - b[2] < 2.5 * h
            && n[3] - n[1] < 2.0 * h
            && figure(&[tokens[i], tokens[k]]).is_some()
    })
}

/// What follows a `FIG.` OCR spoilt: strokes for its `I`, one or two (`FI1G.9A`, `FlG.2`, `F1G. 3`,
/// `F/G 6`, `F\G. 15`, `F1IG.8`), an `R` (`Frg. 7`), a `C` for its `G` (`FIC. 5`). With the
/// strokes it needs its full stop or one of the letters right, as `F16` may be a sign.
fn damaged_fig(upper: &str) -> Option<&str> {
    let t = upper.strip_prefix('F')?;
    let strokes = t.chars().take_while(|c| "I1L|/\\!R".contains(*c)).count();
    let rest = &t[strokes..];
    let after = rest.strip_prefix(['G', 'C'])?;
    let sure = rest.starts_with('G') || after.starts_with('.');
    ((1..=2).contains(&strokes) && sure).then_some(after)
}

/// A reference sign with a capital letter: 2–4 digits and one of `A` to `H` (`29A`, `122B`). Not
/// a numeral by itself (`12V`, `35M`): on a sheet it counts if the description names it.
pub fn is_capital_sign(t: &str) -> bool {
    t.strip_suffix(|c: char| ('A'..='H').contains(&c))
        .is_some_and(|n| n.len() >= 2 && is_numeral(n) && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Words that end a reference-sign term when reading back from its numeral.
const STOP: &[&str] = &[
    "a",
    "an",
    "the",
    "said",
    "of",
    "and",
    "or",
    "to",
    "in",
    "on",
    "with",
    "by",
    "from",
    "for",
    "at",
    "is",
    "are",
    "be",
    "which",
    "that",
    "each",
    "its",
    "their",
    "this",
    "these",
    "those",
    "wherein",
    "comprising",
    "comprises",
    "includes",
    "including",
    "as",
    "via",
    "into",
    "onto",
    "between",
    "such",
    "when",
    "if",
    "then",
    "than",
    "also",
    "may",
    "can",
    "will",
    "has",
    "have",
    "not",
    "where",
    "while",
    "using",
    "through",
    "under",
    "over",
    "above",
    "below",
    "e.g.",
    "i.e.",
    "several",
    "multiple",
    "plurality",
    "some",
    "all",
    "any",
    "another",
    "both",
    "respective",
    "corresponding",
];

/// The same in German and French paragraphs (`die Schraube 14`, `comporte un module 50`): kept
/// apart, as `die` is an English noun too (`the die 12`).
const STOP_GERMAN: &[&str] = &[
    "der",
    "die",
    "das",
    "den",
    "dem",
    "des",
    "ein",
    "eine",
    "einen",
    "einem",
    "einer",
    "eines",
    "kein",
    "keine",
    "jeder",
    "jede",
    "jedes",
    "jeden",
    "jedem",
    "dieser",
    "diese",
    "dieses",
    "diesen",
    "diesem",
    "am",
    "im",
    "an",
    "in",
    "auf",
    "aus",
    "mit",
    "von",
    "vom",
    "zum",
    "zur",
    "zu",
    "bei",
    "für",
    "durch",
    "über",
    "unter",
    "zwischen",
    "nach",
    "vor",
    "und",
    "oder",
    "daß",
    "dass",
    "wobei",
    "als",
    "wie",
    "es",
    "sich",
    "ist",
    "sind",
    "wird",
    "werden",
    "weist",
    "umfasst",
    "umfaßt",
    "ferner",
    "jeweils",
    "mindestens",
    "zumindest",
    "wenigstens",
];
const STOP_FRENCH: &[&str] = &[
    "le",
    "la",
    "les",
    "un",
    "une",
    "des",
    "du",
    "au",
    "aux",
    "ce",
    "cet",
    "cette",
    "ces",
    "chaque",
    "tel",
    "telle",
    "tels",
    "telles",
    "ledit",
    "ladite",
    "lesdits",
    "lesdites",
    "dudit",
    "audit",
    "et",
    "ou",
    "que",
    "qui",
    "dont",
    "dans",
    "par",
    "pour",
    "sur",
    "sous",
    "avec",
    "entre",
    "vers",
    "selon",
    "est",
    "sont",
    "comporte",
    "comportant",
    "comprend",
    "comprenant",
    "appelé",
    "appelée",
    "ceci",
];

/// French prepositions that join the words of a term (`étage de démodulation 52`) but do not
/// start one (`de diffraction 2`).
const JOINS_FRENCH: &[&str] = &["de", "à", "en"];

#[derive(Clone, Copy, PartialEq)]
enum Prose {
    German,
    French,
    /// English and the others.
    Other,
}

/// Whether a line of a description or a claim speaks of the drawings.
pub fn names_drawings(line: &str) -> bool {
    let l = line.to_lowercase();
    [
        "fig",
        "abb",
        "drawing",
        "zeichnung",
        "dessin",
        "図",
        "图",
        "圖",
        "도",
    ]
    .iter()
    .any(|w| l.contains(w))
}

/// Whether the words read as sentences rather than a drawing's labels.
pub fn sentences(tokens: &[&str]) -> bool {
    prose(tokens).is_some()
}

/// The language of a paragraph by its commonest function words, none of them shared. `None`:
/// too few of them to tell.
fn prose(tokens: &[&str]) -> Option<Prose> {
    let (mut de, mut fr, mut en) = (0, 0, 0);
    for t in tokens {
        match trim(t).to_lowercase().as_str() {
            "der" | "das" | "und" | "den" | "dem" | "mit" | "ist" | "von" | "eine" | "einer"
            | "einem" | "wird" | "zur" | "nach" => de += 1,
            "le" | "la" | "les" | "et" | "du" | "une" | "un" | "dans" | "est" | "par" | "pour"
            | "sur" | "selon" => fr += 1,
            "the" | "of" | "and" | "to" | "is" | "for" | "with" | "that" | "by" | "said" => en += 1,
            _ => {}
        }
    }
    if de > fr.max(en) {
        Some(Prose::German)
    } else if fr > de.max(en) {
        Some(Prose::French)
    } else {
        (en > de.max(fr)).then_some(Prose::Other)
    }
}

/// Words before a number that make it something else than a reference sign.
const NOT_BEFORE: &[&str] = &[
    "fig",
    "figs",
    "figure",
    "figures",
    "claim",
    "claims",
    "step",
    "steps",
    "no",
    "number",
    "page",
    "pages",
    "table",
    "equation",
    "formula",
    "example",
    "embodiment",
    // A front page's office code (`United States Patent [19]`, read `(9`).
    "patent",
    "about",
    "approximately",
    "environ",
    "approximativement",
    "etwa",
    "ungefähr",
    "ca",
    "höchstens",
    "mindestens",
    "least",
    "most",
    "than",
    "up",
    "to",
    "of",
    "per",
    "and",
    "or",
    "sheet",
    "item",
    "items",
    "case",
    "cases",
    "type",
    "mode",
    "option",
    "version",
    "phase",
    "stage",
    "round",
    "group",
    "class",
    "level",
    "series",
    // German and French (`Vorrichtung nach Anspruch 10`, `selon la revendication 3`).
    "anspruch",
    "anspruchs",
    "anspruches",
    "ansprüche",
    "ansprüchen",
    "figur",
    "figuren",
    "seite",
    "tabelle",
    "beispiel",
    "schritt",
    "bis",
    "und",
    "oder",
    "revendication",
    "revendications",
    "tableau",
    "exemple",
    "étape",
    "et",
    "ou",
    "de",
    // The office of a publication cited (`EP 4 290 319`, `DE 10 2012 …`, with `de` above).
    "ep",
    "us",
    "wo",
    "jp",
    "fr",
    // Months: a date in the page's header (`22. Juni 1995`, `February 6`).
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "januar",
    "februar",
    "märz",
    "mai",
    "juni",
    "juli",
    "oktober",
    "dezember",
    "janvier",
    "février",
    "mars",
    "avril",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// Words after a number that make it a quantity.
const UNITS: &[&str] = &[
    "mm", "cm", "m", "km", "nm", "µm", "%", "°", "degrees", "volts", "v", "mv", "ma", "a", "w",
    "kw", "hz", "khz", "mhz", "ghz", "s", "ms", "seconds", "minutes", "hours", "days", "times",
    "bits", "bit", "bytes", "kb", "mb", "gb", "tb", "kg", "g", "mg", "ml", "l", "pixels", "px",
    "dpi", "rpm", "°c", "k", "years",
];

/// Chinese and Japanese characters: their text has no spaces, so a word of them next to a
/// numeral comes from a list set numeral first (`127 保護層` over `129 介電層`: `保護層 129`),
/// not from a term (TW I611548 B, JP 2010-192104 A: `16 対物レンズ 16a フランジ部`).
fn han_or_kana(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF)
}

/// The reference signs a Chinese, Japanese or Korean description names, twice or more, right
/// after a word or in brackets or a list after one (`드레인(102)은`, `電極１０、１１`): its words
/// have no spaces around the numeral for `reference_signs` to go by. Not the numbers of figures,
/// claims and dates (`第１`, `図２`, `3月`).
pub fn signs_beside_cjk(texts: &[String]) -> HashSet<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for text in texts {
        let text: Vec<char> = text
            .chars()
            .map(|c| match c {
                '！'..='～' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
                c => c,
            })
            .collect();
        let mut word = None;
        let mut i = 0;
        while i < text.len() {
            let start = i;
            while i < text.len() && (text[i].is_ascii_alphanumeric() || text[i] == '\'') {
                i += 1;
            }
            if i == start {
                // Brackets, commas and spaces go on with the list after a word.
                if !matches!(text[i], '(' | ')' | ',' | '、' | '，' | ' ' | '~' | '-') {
                    word = Some(text[i]);
                }
                i += 1;
                continue;
            }
            let t: String = text[start..i].iter().collect();
            let named = word.is_some_and(|c| {
                (han_or_kana(c) || ('가'..='힣').contains(&c))
                    && !"第図图圖項项年月日제도항년월일".contains(c)
            });
            if named && (is_numeral(&t) || is_capital_sign(&t)) {
                *seen.entry(t).or_default() += 1;
            }
        }
    }
    seen.into_iter()
        .filter_map(|(n, count)| (count >= 2).then_some(n))
        .collect()
}

/// The term the description gives each reference numeral: for every numeral, the words
/// right before it (up to `TERM_WORDS`, back to a stop word or punctuation), and of those
/// the most frequent (`processor 140`, `a body (10)`, `the first detection unit 12`).
/// `texts`: the description's paragraphs.
pub fn reference_signs(texts: &[String]) -> HashMap<String, String> {
    let mut language = Prose::Other;
    let mut words_in = [0; 3];
    let paragraphs: Vec<(Vec<&str>, Prose)> = texts
        .iter()
        .map(|text| {
            let tokens: Vec<&str> = text.split_whitespace().collect();
            // One too short to tell (`un capot 38`) has the language of the one before.
            language = prose(&tokens).unwrap_or(language);
            words_in[language as usize] += tokens.len();
            (tokens, language)
        })
        .collect();
    // The description's language: a European patent has its claims in three, and the terms of
    // the two others count only for a numeral that has none in it.
    let main = [Prose::German, Prose::French, Prose::Other]
        .into_iter()
        .max_by_key(|&l| words_in[l as usize]);
    // Sightings of each numeral's terms: in the main language, in the others.
    let mut seen: HashMap<String, HashMap<String, [usize; 2]>> = HashMap::new();
    for (tokens, language) in &paragraphs {
        let language = *language;
        let stop = match language {
            Prose::German => STOP_GERMAN,
            Prose::French => STOP_FRENCH,
            Prose::Other => &[],
        };
        for (i, raw) in tokens.iter().enumerate() {
            let t = trim(raw);
            if !(is_numeral(t) || is_capital_sign(t)) || i == 0 {
                continue;
            }
            // "(10)" or "10": the term ends right before it, unless punctuation does.
            let before = tokens[i - 1];
            if before.ends_with([',', ';', ':', '.', ')']) && !before.ends_with("e.g.") {
                continue;
            }
            let prev = trim(before).to_lowercase();
            if NOT_BEFORE.contains(&prev.as_str()) {
                continue;
            }
            let next = tokens.get(i + 1).map(|n| trim(n).to_lowercase());
            if next.as_deref().is_some_and(|n| UNITS.contains(&n)) {
                continue;
            }
            // A Chinese or Japanese word right after it: an entry of a list set numeral first
            // (`135 MTJ 137 底部電極`), whose word before belongs to the entry before; or a
            // bilingual front page's code (`ELECTRONIC DEVICE (54) 发明名称`). Not a word that
            // only holds such characters later (`information (63). (57)要約`).
            if tokens
                .get(i + 1)
                .and_then(|n| n.chars().next())
                .is_some_and(han_or_kana)
            {
                continue;
            }
            let mut words = Vec::new();
            let bracketed = raw.starts_with('(');
            for w in tokens[..i].iter().rev() {
                let clean = trim(w);
                let mut lower = clean.to_lowercase();
                // `l'émetteur 10`: the article ends the term; `dispositif d'affichage 12` goes on.
                let elided = (language == Prose::French)
                    .then(|| lower.split_once(['\'', '’']))
                    .flatten()
                    .map(|(a, w)| (a.to_string(), w.to_string()));
                let bare = elided.as_ref().map_or(clean, |(_, w)| w.as_str());
                if words.len() == TERM_WORDS
                    || bare.is_empty()
                    || STOP.contains(&lower.as_str())
                    || stop.contains(&lower.as_str())
                    || stop.contains(&bare) // `d'un mouvement 200`
                    || UNITS.contains(&lower.as_str())
                    || !bare.chars().all(|c| c.is_alphabetic() || c == '-')
                    || bare.chars().any(han_or_kana)
                    || (w.ends_with([',', ';', ':', '.']) && !words.is_empty())
                {
                    break;
                }
                let article = elided.as_ref().is_some_and(|(a, _)| a != "d");
                if let Some((_, w)) = elided.filter(|_| article) {
                    lower = w;
                }
                words.push(lower);
                if w.starts_with('(') || article {
                    break;
                }
            }
            if language == Prose::French {
                while words
                    .last()
                    .is_some_and(|w| JOINS_FRENCH.contains(&w.as_str()))
                {
                    words.pop();
                }
                if let Some(w) = words.last_mut()
                    && let Some(bare) = w.strip_prefix("d'").or(w.strip_prefix("d’"))
                {
                    *w = bare.to_string();
                }
            }
            // Not single letters (`f 1`, `f b 2`: a formula's).
            if words.iter().all(|w| w.chars().count() == 1) {
                continue;
            }
            words.reverse();
            // `term (10)` counts as settled; a bare `term 10` needs a second sighting.
            seen.entry(t.to_string())
                .or_default()
                .entry(words.join(" "))
                .or_default()[usize::from(Some(language) != main)] += if bracketed { 2 } else { 1 };
        }
    }
    seen.into_iter()
        .filter_map(|(n, terms)| {
            // Most frequent; ties: the longer (more specific) term.
            let (term, count) = terms.into_iter().max_by(|a, b| {
                a.1.cmp(&b.1)
                    .then(a.0.len().cmp(&b.0.len()))
                    .then(b.0.cmp(&a.0))
            })?;
            (count.iter().sum::<usize>() >= 2).then_some((n, term))
        })
        .collect()
}

/// `ZEICHNUNGEN SEITE 3`, printed on the drawing sheets of German publications.
fn german_header(line: &Line) -> bool {
    matches!(&line.words[..], [a, b, n, ..]
        if a.text == "ZEICHNUNGEN" && b.text == "SEITE" && trim(&n.text).parse::<u32>().is_ok())
}

/// Whether the words carry a US drawing-sheet header (`Sheet 3 of 9`) or a German one
/// (`ZEICHNUNGEN SEITE 3`): such a page is a drawing sheet even when it holds enough text to
/// pass for a text page (a table, a flowchart).
fn has_sheet_header(lines: &[Line]) -> bool {
    if lines.iter().any(german_header) {
        return true;
    }
    let tokens: Vec<&str> = lines
        .iter()
        .flat_map(|l| l.words.iter().map(|w| w.text.as_str()))
        .collect();
    tokens.windows(4).any(|w| {
        w[0].eq_ignore_ascii_case("sheet")
            && w[2].eq_ignore_ascii_case("of")
            && trim(w[1]).parse::<u32>().is_ok()
            && trim(w[3]).parse::<u32>().is_ok()
    })
}

/// Whether the page is an office's form, by its form number (`Form PCT/ISA/210`): a search report
/// citing `figure 1` on a line of its own is no drawing sheet.
fn office_form(lines: &[Line]) -> bool {
    let words = lines
        .iter()
        .flat_map(|l| l.words.iter().map(|w| w.text.as_str()));
    super::forms::form_number(words).is_some()
}

/// Whether a sheet label (`3/7`) stands at an edge of the page, where drawing sheets have it (a
/// patent class in a search report's table, `A01N 9/22`, is none), or a German sheet header.
pub fn label_at_edge(page: &PageText) -> bool {
    let (w, h) = (page.width as f32, page.height as f32);
    page.lines().any(|l| {
        let tokens: Vec<&str> = l.words.iter().map(|w| w.text.as_str()).collect();
        let at_edge = |at: std::ops::Range<usize>| {
            let b = &l.words[at.start];
            b.x0 < EDGE * w || b.x1 > (1.0 - EDGE) * w || b.y0 < EDGE * h || b.y1 > (1.0 - EDGE) * h
        };
        german_header(l) || sheet_label(&tokens).is_some_and(|(_, _, at)| at_edge(at))
    })
}

/// How far from the page's edge, as a share of its size, a sheet label may begin.
const EDGE: f32 = 0.12;

/// Most words per line (median) on a page of drawing labels.
const LABEL_WORDS: usize = 4;

/// Whether a page that passes for a text page is a drawing sheet: it has a US sheet header
/// (`Sheet 3 of 9`: a table), or a line holding nothing but a figure label (`FIG. 1`) and
/// short lines (box labels; in running text, where a wrapped line can be just `FIG. 8B`,
/// lines have about ten words).
pub fn is_sheet_page(lines: &[Line]) -> bool {
    if office_form(lines) {
        return false;
    }
    if has_sheet_header(lines) {
        return true;
    }
    let figure_line = has_figure_line(lines);
    let mut counts: Vec<usize> = lines
        .iter()
        .map(|l| l.words.len())
        .filter(|&n| n > 0)
        .collect();
    counts.sort_unstable();
    figure_line
        && !super::inid::front_page(lines)
        && counts
            .get(counts.len() / 2)
            .is_some_and(|&m| m <= LABEL_WORDS)
}

/// Whether a page's lines are short like a sheet's labels (median words per line at most
/// `LABEL_WORDS`), not a text page's.
pub fn short_lines(lines: &[Line]) -> bool {
    // CJK lines have few spaces: a "word" there is about three characters (a JP text
    // line read by OCR is one word, and is no label line).
    let mut counts: Vec<usize> = lines
        .iter()
        .map(|l| {
            let cjk = l
                .words
                .iter()
                .flat_map(|w| w.text.chars())
                .filter(|&c| crate::pipeline::layout::digital::cjk(c))
                .count();
            l.words.len().max(cjk / 3)
        })
        .filter(|&n| n > 0)
        .collect();
    counts.sort_unstable();
    counts
        .get(counts.len() / 2)
        .is_some_and(|&m| m <= LABEL_WORDS)
}

/// A list of reference signs (TW `【符號說明】`: `20 ： 基板` a row) that OCR read as two
/// columns, numerals in one and terms in the other (owner's TW I938972 B, pp. 30–32: taken
/// for drawing sheets, its 300 characters lost): the rows put back together, top to bottom,
/// the other lines (a header, the page number) in their places. `None` for any other page.
pub fn sign_list(lines: &[Line]) -> Option<Vec<Line>> {
    let colon = |t: &str| !t.is_empty() && t.chars().all(|c| c == ':' || c == '：');
    // A reference numeral (`20`, `21N`, `24'P`, OCR splitting it: `2 2 T`), maybe a colon.
    let numeral = |l: &Line| {
        let t: String = l
            .words
            .iter()
            .map(|w| w.text.as_str())
            .filter(|t| !colon(t))
            .collect();
        let t = t.trim_end_matches([':', '：']);
        t.starts_with(|c: char| c.is_ascii_digit())
            && t.chars().count() <= 6
            && t.chars()
                .all(|c| c.is_ascii_alphanumeric() || "'’".contains(c))
    };
    let cjk = |l: &Line| {
        l.words
            .iter()
            .flat_map(|w| w.text.chars())
            .any(crate::pipeline::layout::digital::cjk)
    };
    let span = |l: &Line| {
        let y0 = l.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
        let y1 = l.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
        let x0 = l.words.iter().map(|w| w.x0).fold(f32::MAX, f32::min);
        let x1 = l.words.iter().map(|w| w.x1).fold(f32::MIN, f32::max);
        (y0, y1, x0, x1)
    };
    let lines: Vec<&Line> = lines.iter().filter(|l| !l.words.is_empty()).collect();
    let nums: Vec<usize> = (0..lines.len()).filter(|&i| numeral(lines[i])).collect();
    if nums.len() < SIGN_ROWS {
        return None;
    }
    // Each numeral with the CJK line to its right on the same row.
    let mut partner: Vec<Option<usize>> = vec![None; lines.len()];
    let mut taken = vec![false; lines.len()];
    for &n in &nums {
        let (y0, y1, _, x1) = span(lines[n]);
        let best = (0..lines.len())
            .filter(|&t| !taken[t] && !numeral(lines[t]) && cjk(lines[t]))
            .filter_map(|t| {
                let (ty0, ty1, tx0, _) = span(lines[t]);
                let overlap = y1.min(ty1) - y0.max(ty0);
                (tx0 > x1 && overlap > 0.5 * (y1 - y0).min(ty1 - ty0)).then_some((t, tx0 - x1))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((t, _)) = best {
            partner[n] = Some(t);
            taken[t] = true;
        }
    }
    let paired = nums.iter().filter(|&&n| partner[n].is_some()).count();
    if paired * 10 < nums.len() * 7 {
        return None;
    }
    let mut rows: Vec<Line> = (0..lines.len())
        .filter(|&i| !taken[i])
        .map(|i| {
            let mut words = lines[i].words.clone();
            if let Some(t) = partner[i] {
                if !words.iter().any(|w| colon(&w.text)) {
                    // The colon OCR put with the term (`：基板`) stays there.
                    words.extend(lines[t].words.iter().cloned());
                } else {
                    words.extend(lines[t].words.iter().cloned().map(|mut w| {
                        w.text = w.text.trim_start_matches([':', '：']).to_string();
                        w
                    }));
                }
            }
            Line { words }
        })
        .collect();
    rows.sort_by(|a, b| span(a).0.total_cmp(&span(b).0));
    Some(rows)
}

/// How many reference numerals in a column make a list of reference signs.
const SIGN_ROWS: usize = 8;

/// Whether a line starts a figure caption as papers print them (`Figure 3:`, `Fig. 2.`,
/// `FIGURE 1.`, `Fig.4`): where a flowchart may be in non-patent literature.
pub fn has_caption(lines: &[Line]) -> bool {
    lines.iter().any(|l| {
        let mut t = l.words.iter().map(|w| w.text.as_str());
        let (Some(first), next) = (t.next(), t.next()) else {
            return false;
        };
        let lower = first.to_lowercase();
        let number = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
        match lower
            .strip_prefix("figure")
            .or_else(|| lower.strip_prefix("fig."))
        {
            Some("") => next.is_some_and(number),
            Some(rest) => number(rest),
            None => lower == "fig" && next.is_some_and(number),
        }
    })
}

/// Whether a line holds nothing but a figure label (`FIG. 1`), and one of the page's own: not
/// the number of the abstract's figure (`names_abstract_figure`).
pub fn has_figure_line(lines: &[Line]) -> bool {
    (0..lines.len()).any(|i| figure_line(&lines[i]) && !names_abstract_figure(lines, i))
}

/// Whether line `i`, a figure label, stands under a heading naming the figure chosen for the
/// abstract (`【指定代表圖】` over `圖8`).
fn names_abstract_figure(lines: &[Line], i: usize) -> bool {
    lines[i.saturating_sub(2)..=i].iter().any(|l| {
        let t = l.text().to_lowercase();
        REPRESENTATIVE.iter().any(|h| t.contains(h))
    })
}

/// Whether a line is a figure label and nothing else (`FIG. 3`, `圖2`).
fn figure_line(l: &Line) -> bool {
    let tokens: Vec<&str> = l.words.iter().map(|w| w.text.as_str()).collect();
    figure(&tokens).is_some_and(|(_, len)| len == tokens.len())
}

/// Sheet labels misread set right from the run they stand in: sheets are numbered on from page
/// to page, so `4/26, 88/270, 6/26` is `5/26` (WO 2023/043908 p. 5, a sign and a word read
/// as a label), and a lone `755/755` in a document of 80 pages is none. `labels`: each sheet's
/// page and label.
pub fn settle_labels(labels: &mut [(usize, Option<(u32, u32)>)], pages: usize) {
    let offset = |page: usize, n: u32| i64::from(n) - page as i64;
    // One run, its total read in two ways (`35/67`, `37/61`): the commoner one, else the
    // smaller.
    let mut totals: HashMap<i64, HashMap<u32, usize>> = HashMap::new();
    for &(page, label) in labels.iter() {
        if let Some((n, m)) = label {
            *totals
                .entry(offset(page, n))
                .or_default()
                .entry(m)
                .or_default() += 1;
        }
    }
    for (page, label) in labels.iter_mut() {
        if let Some((n, m)) = label
            && let Some((&total, _)) = totals[&offset(*page, *n)]
                .iter()
                .filter(|&(&t, _)| *n <= t)
                .max_by_key(|&(&t, &count)| (count, std::cmp::Reverse(t)))
        {
            *m = total;
        }
    }
    // Each run: where it starts in the document, its total, its first and last page, its sheets.
    let mut runs: Vec<(i64, u32, usize, usize, usize)> = Vec::new();
    for &(page, label) in labels.iter() {
        let Some((n, m)) = label else { continue };
        let at = offset(page, n);
        match runs.iter_mut().find(|r| (r.0, r.1) == (at, m)) {
            Some(r) => (r.3, r.4) = (page, r.4 + 1),
            None => runs.push((at, m, page, page, 1)),
        }
    }
    for (page, label) in labels.iter_mut() {
        let Some((n, m)) = *label else {
            // Between two labelled sheets of a run.
            *label = runs
                .iter()
                .find(|r| (r.2..=r.3).contains(page))
                .map(|r| ((r.0 + *page as i64) as u32, r.1));
            continue;
        };
        let own = runs
            .iter()
            .find(|r| (r.0, r.1) == (offset(*page, n), m))
            .map_or(1, |r| r.4);
        let better = runs
            .iter()
            .filter(|r| r.4 >= 2 && r.4 > own)
            .filter_map(|r| {
                let k = u32::try_from(r.0 + *page as i64).ok()?;
                let inside = (r.2..=r.3).contains(page);
                // Past the run's ends only a label alone, as its first or last sheet.
                let end = own == 1 && r.4 >= 3 && (m == r.1 || k == 1 || k == r.1);
                ((1..=r.1).contains(&k) && (inside || end)).then_some((r.4, (k, r.1)))
            })
            .max();
        if let Some((_, l)) = better {
            *label = Some(l);
        } else if own == 1 && m >= 100 && m as usize > pages {
            *label = None;
        }
    }
}

/// Fills sheet labels missing from a run of drawing sheets (`None` entries between or next
/// to labelled sheets) from their neighbours: `1/7, ?, 3/7` → `2/7`.
pub fn fill_labels(labels: &mut [Option<(u32, u32)>]) {
    for i in 0..labels.len() {
        if labels[i].is_some() {
            continue;
        }
        let before = labels[..i]
            .iter()
            .rev()
            .position(Option::is_some)
            .map(|k| (k + 1, labels[i - k - 1].unwrap()));
        let after = labels[i + 1..]
            .iter()
            .position(Option::is_some)
            .map(|k| (k + 1, labels[i + 1 + k].unwrap()));
        labels[i] = match (before, after) {
            (Some((d, (n, m))), _) if n + d as u32 <= m => Some((n + d as u32, m)),
            (_, Some((d, (n, m)))) if n > d as u32 => Some((n - d as u32, m)),
            _ => None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lone(t: &str, x: f32, y: f32) -> Line {
        Line {
            words: vec![Word {
                text: t.into(),
                x0: x,
                y0: y,
                x1: x + 30.0,
                y1: y + 30.0,
                style: Default::default(),
            }],
        }
    }

    #[test]
    fn sequence_listings_are_no_drawing_sheets() {
        let codes = ["Ser", "Thr", "Lys", "Pro", "Gly"];
        let page: Vec<Line> = (0..30)
            .map(|k| {
                lone(
                    codes[k % 5],
                    100.0 + 60.0 * (k % 6) as f32,
                    100.0 * (k / 6) as f32,
                )
            })
            .collect();
        assert!(text_like(&page) && sheet(&page).is_none());
    }

    #[test]
    fn sheet_labels_are_at_the_pages_edge() {
        let page = |x: f32, y: f32| PageText {
            width: 2480,
            height: 3508,
            paragraphs: vec![crate::pipeline::ocr::Paragraph {
                lines: vec![lone("9/22", x, y)],
            }],
            ..Default::default()
        };
        assert!(label_at_edge(&page(1200.0, 150.0)) && label_at_edge(&page(2300.0, 1700.0)));
        // EP 0 000 017 A1's search report: the class `A01N 9/22` in its table.
        assert!(!label_at_edge(&page(1900.0, 900.0)));
    }

    fn words(t: &str, y: f32) -> Line {
        let words = t.split(' ').map(|w| lone(w, 100.0, y).words.remove(0));
        Line {
            words: words.collect(),
        }
    }

    #[test]
    fn a_header_up_the_side_takes_no_signs_with_it() {
        let at = |t: &str, b: [f32; 4]| {
            let mut l = lone(t, 0.0, 0.0);
            let w = &mut l.words[0];
            (w.x0, w.y0, w.x1, w.y1) = (b[0], b[1], b[2], b[3]);
            l
        };
        let page = [
            at("3/8", [100.0, 1500.0, 140.0, 1600.0]),
            at("2024", [100.0, 400.0, 140.0, 800.0]),
            at("304", [900.0, 1520.0, 980.0, 1560.0]),
        ];
        let s = sheet_of(&page);
        assert_eq!((s.label, s.numerals), (Some((3, 8)), vec!["304".into()]));
    }

    #[test]
    fn german_sheet_headers() {
        // DE 44 44 583 A1, sheet 3: a flowchart of full sentences, its `Fig. 4` handwritten.
        let page = [
            words("ZEICHNUNGEN SEITE 3 Nummer: DE 44 44 583 A1", 100.0),
            words("Int. Cl.: GO6F 17/17", 140.0),
            words("MACHE GRAD DER APPROXIMATIONSFUNKTION", 700.0),
            words("7/9. 4", 800.0),
            words("111", 900.0),
        ];
        assert!(is_sheet_page(&page));
        let s = sheet_of(&page);
        assert_eq!(
            (s.label, s.numerals),
            (None, vec!["4".into(), "111".into()])
        );
        assert_eq!(sheet_label(&["Cl.:", "GO6F", "17/17"]), None);
        assert_eq!(sheet_label(&["Cl.:", "G", "06", "F", "17/17"]), None);
        // DE 38 22 113 A1: none of the handwritten signs read.
        assert!(sheet(&page[..2]).is_some());
        assert_eq!(sheet_label(&["508", "025/761"]), None);
        assert!(sheet_label(&["1995", "17/17"]).is_some());
        assert!(!is_sheet_page(&[words(
            "Zeichnungen, Seite 3 von oben",
            100.0
        )]));
    }

    #[test]
    fn a_search_report_is_no_drawing_sheet() {
        // WO 2012/139641 A1: a cited document's `Figur 1` on a line of its own.
        let mut page: Vec<Line> = ["Figur 1", "A", "1-11", "12", "14"]
            .iter()
            .enumerate()
            .map(|(k, t)| lone(t, 100.0, 100.0 * k as f32))
            .collect();
        assert!(is_sheet_page(&page) && sheet(&page).is_some());
        page.push(words(
            "Form PCT/ISA/210 (second sheet) (April 2005)",
            3000.0,
        ));
        assert!(!is_sheet_page(&page) && sheet(&page).is_none());
    }

    #[test]
    fn paragraph_numbers_are_on_no_drawing_sheet() {
        // JP 7 443 652 B2 p. 14: formulas as pictures, margin numbers in tens.
        let mut page = vec![
            lone("【数６】", 100.0, 100.0),
            lone("10", 1500.0, 400.0),
            lone("【００７６】", 100.0, 500.0),
            lone("ここで、", 100.0, 540.0),
            lone("20", 1500.0, 800.0),
        ];
        assert!(!text_like(&page), "one number could be a label");
        page.push(lone("【００７７】", 100.0, 900.0));
        assert!(text_like(&page) && sheet(&page).is_none());
    }

    #[test]
    fn a_front_page_is_no_drawing_sheet() {
        // JP 2024-177045 A, a scan: short fields, each line one word to OCR, and `【図１】`
        // above the abstract's figure.
        let fields = [
            "(19)日本国特許庁(JP)",
            "(51)Int.Cl.",
            "(21)出願番号",
            "(22)出願日",
            "(71)出願人",
            "公司",
            "INA",
            "（54）【発明の名称】工事指向",
            "【図１】",
            "22",
            "5",
        ];
        let page = |texts: &[&str]| -> Vec<Line> {
            let line = |(k, t): (usize, &&str)| lone(t, 100.0, 100.0 * k as f32);
            texts.iter().enumerate().map(line).collect()
        };
        assert!(!is_sheet_page(&page(&fields)));
        assert_eq!(sheet(&page(&fields)), None);
        // Numerals in brackets on a drawing.
        let labels = ["FIG. 1", "(11)", "(12)", "(21)", "(22)", "(51)", "(54)"];
        assert!(is_sheet_page(&page(&labels)) && sheet(&page(&labels)).is_some());
    }

    #[test]
    fn an_abstract_page_without_reference_signs_is_no_drawing_sheet() {
        // TW 202014437 A p. 2: `【指定代表圖】` over `圖8`, `無` (none) under the list of signs.
        let texts = [
            "【發明摘要】",
            "【中文發明名稱】",
            "使用抗體之癌症治療",
            "【中文】",
            "癌症。本發明亦提供一種用於此用途的套組及產品。",
            "【指定代表圖】",
            "圖8",
            "【代表圖之符號簡單說明】",
            "無",
        ];
        let line = |(k, t): (usize, &&str)| lone(t, 100.0, 100.0 * k as f32);
        let mut page: Vec<Line> = texts.iter().enumerate().map(line).collect();
        assert!(!has_figure_line(&page) && !is_sheet_page(&page) && sheet(&page).is_none());
        // With a figure of its own, reference signs above its label, it is one.
        for (k, t) in ["10", "12", "14", "圖1"].iter().enumerate() {
            page.push(lone(t, 400.0, 2000.0 + 100.0 * k as f32));
        }
        assert!(has_figure_line(&page) && is_sheet_page(&page) && sheet(&page).is_some());
    }

    #[test]
    fn the_abstracts_figure_makes_no_drawing_sheet() {
        // TW I611548 B: `【指定代表圖】` over `圖2`, then the list of its reference signs.
        let pair = |n: &str, t: &str, y: f32| Line {
            words: [(n, 100.0), (t, 300.0)]
                .iter()
                .map(|&(s, x)| Word {
                    text: s.into(),
                    x0: x,
                    y0: y,
                    x1: x + 30.0 * s.chars().count() as f32,
                    y1: y + 30.0,
                    style: Default::default(),
                })
                .collect(),
        };
        let list = [
            "121'", "123'", "125", "127", "129", "131", "132", "133", "135",
        ]
        .iter()
        .enumerate()
        .map(|(k, n)| pair(n, "金屬層介電層", 200.0 + 50.0 * k as f32));
        let page: Vec<Line> = [lone("【指定代表圖】", 100.0, 0.0), lone("圖2", 150.0, 50.0)]
            .into_iter()
            .chain(list.clone())
            .collect();
        assert!(text_like(&page));
        // The same label without that heading is the page's own: a sheet may hold such a list.
        let own: Vec<Line> = [lone("圖2", 150.0, 50.0)].into_iter().chain(list).collect();
        assert!(!text_like(&own));
    }

    #[test]
    fn margin_line_numbers_make_no_drawing_sheet() {
        // An EP description page whose table is an image: its margin numbers 5 … 55.
        let page: Vec<Line> = (1..=11)
            .map(|k| lone(&(5 * k).to_string(), 100.0, 250.0 * k as f32))
            .collect();
        assert!(text_like(&page) && sheet(&page).is_none());
        // A flowchart's step numbers, in tens: still a sheet.
        let chart: Vec<Line> = (1..=6)
            .map(|k| lone(&(10 * k).to_string(), 800.0, 300.0 * k as f32))
            .collect();
        assert!(!text_like(&chart) && sheet(&chart).is_some());
    }

    #[test]
    fn figure_letters_read_as_digits() {
        let labels: Vec<String> = [
            "2", "64", "6B", "6C", "6Z", "644", "648", "64D", "7D", "8B", "94", "9B",
        ]
        .iter()
        .map(|n| format!("FIG. {n}"))
        .collect();
        let fixed = repair_figure_letters(&labels);
        let want: Vec<String> = [
            "2", "6A", "6B", "6C", "6Z", "6AA", "6AB", "6AD", "7D", "8B", "9A", "9B",
        ]
        .iter()
        .map(|n| format!("FIG. {n}"))
        .collect();
        assert_eq!(fixed, want);
        // A document that really has large figure numbers keeps them.
        let big: Vec<String> = ["12", "24", "44", "45", "46"]
            .iter()
            .map(|n| format!("FIG. {n}"))
            .collect();
        assert_eq!(repair_figure_letters(&big), big);
        // KR 10-1444091 B1: 24 is no `2A` between 23 and 25.
        let run: Vec<String> = ["1", "2a", "2b", "3", "4", "5", "6", "23", "24", "25"]
            .iter()
            .map(|n| format!("FIG. {n}"))
            .collect();
        assert_eq!(repair_figure_letters(&run), run);
        // US 7 106 627 B2: mostly figures above 20, `15B` beside `15A`.
        let many = "14 15A 158 16 21 22 23 24 25 26 27 28"
            .split(' ')
            .map(|n| format!("FIG. {n}"))
            .collect::<Vec<_>>();
        let fixed = repair_figure_letters(&many);
        assert_eq!(fixed[2], "FIG. 15B");
        assert_eq!(fixed[3..], many[3..]);
        // EP 0 804 331 B1: `2B` beside `2A`, and a figure 28.
        let fig = |n: &str| format!("FIG. {n}");
        let both: Vec<String> = "1 2 2A 28 4 6 7 8 9 12 14 20 21 22 24 26 27 28 29 30"
            .split(' ')
            .map(fig)
            .collect();
        let fixed = repair_figure_letters(&both);
        assert_eq!(fixed[3], "FIG. 2B");
        assert_eq!((&fixed[..3], &fixed[4..]), (&both[..3], &both[4..]));
    }

    #[test]
    fn japanese_figure_labels() {
        assert_eq!(figure(&["【図９】"]), Some(("FIG. 9".into(), 1)));
        assert_eq!(figure(&["【図１２】"]), Some(("FIG. 12".into(), 1)));
        assert_eq!(figure(&["図3"]), Some(("FIG. 3".into(), 1)));
        assert_eq!(figure(&["図面"]), None);
        assert_eq!(figure(&["도면3"]), Some(("FIG. 3".into(), 1)));
        assert_eq!(figure(&["【도면12】"]), Some(("FIG. 12".into(), 1)));
        assert_eq!(figure(&["图5"]), Some(("FIG. 5".into(), 1)));
        assert_eq!(figure(&["圖2"]), Some(("FIG. 2".into(), 1)));
        assert_eq!(figure(&["图1所示"]), None);
    }

    #[test]
    fn figure_numbers_as_printed() {
        assert_eq!(figure(&["FIG.", "3Q2"]), Some(("FIG. 3Q2".into(), 2)));
        assert_eq!(figure(&["Fig.", "4d"]), Some(("FIG. 4d".into(), 2)));
        assert_eq!(figure(&["FIG.12B1"]), Some(("FIG. 12B1".into(), 1)));
        assert_eq!(figure(&["FIG.4d"]), Some(("FIG. 4d".into(), 1)));
        assert_eq!(figure(&["FIG.", "3abcd"]), None);
        assert_eq!(figure(&["FIG.", "3-5"]), None);
        assert_eq!(figure(&["FIG.", "10(a)"]), Some(("FIG. 10(a)".into(), 2)));
        assert_eq!(figure(&["FIG.10(b)"]), Some(("FIG. 10(b)".into(), 1)));
        assert_eq!(
            figure(&["FIG.", "10", "(a)"]),
            Some(("FIG. 10(a)".into(), 3))
        );
        assert_eq!(figure(&["Fig.", "3(ii)."]), Some(("FIG. 3(ii)".into(), 2)));
        assert_eq!(figure(&["FIG.", "10(a"]), None);
        assert_eq!(figure(&["Abb.", "6"]), Some(("FIG. 6".into(), 2)));
        assert_eq!(figure(&["Abbildung", "3b"]), Some(("FIG. 3b".into(), 2)));
        assert_eq!(figure(&["Abbildungen", "3"]), None);
        // Spoilt by OCR (US 7 106 627 B2, US 2012/0063813 A1, US 9 041 087 B2), with several
        // letters after the number; signs that only look alike.
        for (t, n) in [
            ("FI1G.9A", "9A"),
            ("FlG.2", "2"),
            ("F1IG.8", "8"),
            ("F\\G.15b", "15b"),
        ] {
            assert_eq!(figure(&[t]), Some((format!("FIG. {n}"), 1)), "{t}");
        }
        assert_eq!(figure(&["F/G", "6AB"]), Some(("FIG. 6AB".into(), 2)));
        assert_eq!(figure(&["FIC.", "5"]), Some(("FIG. 5".into(), 2)));
        for t in ["F16", "FIC", "FC", "FLC", "F1"] {
            assert_eq!(figure(&[t, "7"]), None, "{t}");
        }
        // Written out, in brackets, with a dash.
        assert_eq!(figure(&["Figure", "1"]), Some(("FIG. 1".into(), 2)));
        assert_eq!(figure(&["Figur", "24"]), Some(("FIG. 24".into(), 2)));
        assert_eq!(figure(&["[Fig.", "2]"]), Some(("FIG. 2".into(), 2)));
        assert_eq!(figure(&["Fig-3"]), Some(("FIG. 3".into(), 1)));
        assert_eq!(figure(&["Figures", "3"]), None);
        assert_eq!(figure(&["Figuren", "3"]), None);
        assert_eq!(figure(&["FIG.", "12(¢)"]), Some(("FIG. 12(c)".into(), 2)));
        assert_eq!(
            figure(&["FIG.", "10", "shows"]),
            Some(("FIG. 10".into(), 2))
        );
    }

    #[test]
    fn paper_captions() {
        let l = |t: &str| Line {
            words: t
                .split(' ')
                .map(|w| crate::pipeline::ocr::Word {
                    text: w.into(),
                    x0: 0.0,
                    y0: 0.0,
                    x1: 1.0,
                    y1: 1.0,
                    style: Default::default(),
                })
                .collect(),
        };
        for t in [
            "Figure 3: The pipeline",
            "Fig. 2. Results",
            "FIGURE 1. A storyboard",
            "Fig.4 Overview",
        ] {
            assert!(has_caption(&[l(t)]), "{t}");
        }
        for t in ["Figures show that", "as shown in Fig. 3", "Fig leaves"] {
            assert!(!has_caption(&[l(t)]), "{t}");
        }
    }
    use crate::pipeline::ocr::Word;

    /// Lines one under another (the header band is the sheet label's line).
    fn lines(text: &[&str]) -> Vec<Line> {
        text.iter()
            .enumerate()
            .map(|(i, l)| Line {
                words: l
                    .split_whitespace()
                    .map(|t| Word {
                        text: t.into(),
                        x0: 0.0,
                        y0: 2.0 * i as f32,
                        x1: 1.0,
                        y1: 2.0 * i as f32 + 1.0,
                        style: Default::default(),
                    })
                    .collect(),
            })
            .collect()
    }

    #[test]
    fn sheets_are_read() {
        let s = sheet(&lines(&[
            "U.S. Patent Jun. 15, 1999 Sheet 2 of 9 5,913,228",
            "FIG. 2",
            "102 104 106 104",
            "Prior Art",
        ]))
        .unwrap();
        assert_eq!(s.label, Some((2, 9)));
        assert_eq!(s.figures, ["FIG. 2"]);
        assert_eq!(s.numerals, ["102", "104", "106"]);
        assert!(s.words.contains(&"Prior".to_string()));
        let s = sheet(&lines(&[
            "EP 22 917 455.2 DRAWING (06.07.2023) 1/3 - 2/3",
            "FIG.1 FIG. 2A",
            "10 11 12a",
        ]))
        .unwrap();
        assert_eq!(s.label, Some((1, 3)));
        assert_eq!(s.figures, ["FIG. 1", "FIG. 2A"]);
        assert_eq!(s.numerals, ["10", "11", "12a"]);
        // A page with a word or two is not a drawing sheet.
        assert_eq!(sheet(&lines(&["Blank page"])), None);
    }

    #[test]
    fn numerals() {
        for t in ["10", "110a", "702'", "1", "9999"] {
            assert!(is_numeral(t), "{t}");
        }
        for t in ["0", "012", "10000", "10AB", "S310", "5,913"] {
            assert!(!is_numeral(t), "{t}");
        }
    }

    #[test]
    fn capital_signs() {
        for t in ["29A", "122B", "1040H"] {
            assert!(is_capital_sign(t) && !is_numeral(t), "{t}");
        }
        for t in ["5G", "12V", "29", "29a", "A12", "012A", "10AB"] {
            assert!(!is_capital_sign(t), "{t}");
        }
        let text = ["The gate 29A and", "a gate 29A is"].map(String::from);
        assert_eq!(
            reference_signs(&text).get("29A").map(String::as_str),
            Some("gate")
        );
    }

    #[test]
    fn signs_named_without_spaces() {
        let texts = [
            "소스(101) 및 드레인(102, 103)은 제 2 도의 게이트 전극(29A)",
            "드레인(102)과 소스(101), 게이트 전극(29A)은 2001년 12월 18일",
            "第１の電極１０、１１は図１２に示す。電極１０、１１の",
            "図１２、第１４項、図１２、第１４項",
        ]
        .map(String::from);
        let mut named: Vec<String> = signs_beside_cjk(&texts).into_iter().collect();
        named.sort();
        assert_eq!(named, ["10", "101", "102", "11", "29A"]);
    }

    #[test]
    fn terms_from_the_description() {
        let texts = vec![
            "The wireless keyboard (1) comprises a body (10), several keys (11) disposed on the body 10, \
             a first detection unit 12 and a second detection unit (13). The processor 140 identifies \
             the change. FIG. 5 shows step 20 of claim 3, using 5 volts and 256 MB."
                .to_string(),
            "The first detection unit 12 is coupled to the processor 140.".to_string(),
        ];
        let r = reference_signs(&texts);
        assert_eq!(r.get("10").map(String::as_str), Some("body"));
        assert_eq!(r.get("11").map(String::as_str), Some("keys"));
        assert_eq!(
            r.get("12").map(String::as_str),
            Some("first detection unit")
        );
        assert_eq!(
            r.get("13").map(String::as_str),
            Some("second detection unit")
        );
        assert_eq!(r.get("140").map(String::as_str), Some("processor"));
        assert_eq!(r.get("1").map(String::as_str), Some("wireless keyboard"));
        for n in ["5", "20", "3", "256"] {
            assert!(!r.contains_key(n), "{n}");
        }
        // A US front page's office code (US 4 041 467: `[19]` read `(9`).
        assert!(reference_signs(&["United States Patent (9".to_string()]).is_empty());
        // Claims referred to in German and French.
        let de = "Vorrichtung nach Anspruch 10, Verfahren nach einem der Ansprüche 1 bis 9";
        let fr = "appareil selon la revendication 3";
        assert!(reference_signs(&[de, de, fr, fr].map(String::from)).is_empty());
        // No articles in German and French terms, which had parted one term into several.
        let de = "Die Bremse weist eine Schraube 14 auf, wobei die Schraube 14 mit dem \
                  mobilen Endgerät 100 und der Scheibe (17) verbunden ist.";
        let r = reference_signs(&[de, de].map(String::from));
        for (n, term) in [
            ("14", "schraube"),
            ("100", "mobilen endgerät"),
            ("17", "scheibe"),
        ] {
            assert_eq!(r.get(n).map(String::as_str), Some(term));
        }
        let fr = "Le circuit comporte un étage de démodulation 52, relié par l'émetteur 10 \
                  à la paroi du tube 20 et au dispositif d’affichage 12 selon le réseau \
                  de diffraction 2.";
        let r = reference_signs(&[fr, fr].map(String::from));
        for (n, term) in [
            ("52", "étage de démodulation"),
            ("10", "émetteur"),
            ("20", "tube"),
            ("12", "dispositif d’affichage"),
            ("2", "réseau de diffraction"),
        ] {
            assert_eq!(r.get(n).map(String::as_str), Some(term));
        }
        // A short paragraph follows the language of the one before; publications cited.
        let r = reference_signs(&[fr, "un capot 38", "bord d'un tel capot 38"].map(String::from));
        assert_eq!(r.get("38").map(String::as_str), Some("capot"));
        let cited =
            "wie aus der EP 4 290 319 und der DE 10 2012 001 bekannt, nach Teil des Anspruchs 1";
        assert!(reference_signs(&[cited, cited].map(String::from)).is_empty());
        // The claims' other languages do not outvote the description's.
        let en = "The device of the user is joined by the wireless link 304 to the network, and \
                  the wireless link 304 is closed by the user of the network after that.";
        let fr = "la liaison sans fil 304 et la liaison sans fil 304 sur le réseau";
        let r = reference_signs(&[en, fr, fr].map(String::from));
        assert_eq!(r.get("304").map(String::as_str), Some("wireless link"));
        // `die` is a noun in English.
        let en = "The wafer is cut with the upper die 12 of the press.";
        let r = reference_signs(&[en, en].map(String::from));
        assert_eq!(r.get("12").map(String::as_str), Some("upper die"));
        // A Chinese list of reference signs, numeral first, twice: no terms from it.
        let list = "127 保護層 129 介電層 131 底部部分 135 MTJ 137 底部電極".to_string();
        assert!(reference_signs(&[list.clone(), list]).is_empty());
        // A bilingual front page: the English term before a code run into Japanese counts.
        let front = "as image interest degree information (63). (57)要約".to_string();
        assert_eq!(
            reference_signs(&[front]).get("63").map(String::as_str),
            Some("image interest degree information")
        );
        // Korean terms before their numerals still count.
        let ko = "도즈 모드 2020".to_string();
        assert_eq!(
            reference_signs(&[ko.clone(), ko])
                .get("2020")
                .map(String::as_str),
            Some("도즈 모드")
        );
    }

    #[test]
    fn misread_labels_follow_their_run() {
        let settled = |l: &[(u32, u32)], pages| {
            let mut l: Vec<_> = l
                .iter()
                .enumerate()
                .map(|(p, &l)| (p + 9, Some(l)))
                .collect();
            settle_labels(&mut l, pages);
            l.into_iter().map(|(_, l)| l).collect::<Vec<_>>()
        };
        let run = |n: std::ops::RangeInclusive<u32>, m| n.map(|n| Some((n, m))).collect::<Vec<_>>();
        // Inside the run, two together, at its ends, and its total misread.
        assert_eq!(
            settled(&[(1, 5), (2, 5), (88, 270), (4, 5)], 20),
            run(1..=4, 5)
        );
        assert_eq!(
            settled(&[(1, 9), (2, 9), (1, 4), (2, 4), (5, 9)], 20),
            run(1..=5, 9)
        );
        assert_eq!(
            settled(&[(1, 73), (2, 31), (3, 31), (4, 31)], 99),
            run(1..=4, 31)
        );
        assert_eq!(
            settled(&[(1, 4), (2, 4), (3, 4), (3, 4)], 20),
            run(1..=4, 4)
        );
        assert_eq!(settled(&[(5, 67), (6, 67), (7, 61)], 99), run(5..=7, 67));
        assert_eq!(settled(&[(1, 73), (2, 31)], 99), run(1..=2, 31));
        // Two documents in one file stay as they are; so does a label alone.
        let two = [(1, 3), (2, 3), (3, 3), (1, 2), (2, 2)];
        assert_eq!(settled(&two, 20), two.map(Some));
        assert_eq!(settled(&[(12, 40)], 1), [Some((12, 40))]);
        // A sign with a stroke, in a short document.
        assert_eq!(settled(&[(14, 15), (15, 15), (755, 755)], 80)[2], None);
    }

    #[test]
    fn missing_labels_are_filled() {
        let mut l = vec![Some((1, 4)), None, Some((3, 4)), None];
        fill_labels(&mut l);
        assert_eq!(l, [Some((1, 4)), Some((2, 4)), Some((3, 4)), Some((4, 4))]);
        let mut l = vec![None, Some((2, 3))];
        fill_labels(&mut l);
        assert_eq!(l, [Some((1, 3)), Some((2, 3))]);
        let mut l = vec![None, None];
        fill_labels(&mut l);
        assert_eq!(l, [None, None]);
    }

    #[test]
    fn a_list_of_reference_signs_in_two_columns_is_put_back_together() {
        let at = |t: &str, x: f32, y: f32| Word {
            text: t.into(),
            x0: x,
            y0: y,
            x1: x + 40.0,
            y1: y + 30.0,
            style: Default::default(),
        };
        let terms = [
            "基板",
            "井區",
            "頂表面",
            "隔離區",
            "突出鰭片",
            "虛設閘極堆疊",
            "凹部",
            "介面層",
            "閘極間隔物",
        ];
        let nums = ["20", "21N", "22T", "22", "24'N", "30", "40", "52A", "38"];
        let mut page: Vec<Line> = vec![Line {
            words: vec![at("114年08月28日所提修正", 600.0, 10.0)],
        }];
        for (k, n) in nums.iter().enumerate() {
            let y = 100.0 + 60.0 * k as f32;
            let mut words = vec![at(n, 100.0, y)];
            if k % 2 == 0 {
                words.push(at("：", 160.0, y));
            }
            page.push(Line { words });
        }
        for (k, t) in terms.iter().enumerate() {
            page.push(Line {
                words: vec![at(t, 500.0, 102.0 + 60.0 * k as f32)],
            });
        }
        let rows: Vec<String> = sign_list(&page).unwrap().iter().map(Line::text).collect();
        assert_eq!(rows[0], "114年08月28日所提修正");
        assert_eq!(rows[1], "20 ： 基板");
        assert_eq!(rows[2], "21N 井區");
        assert_eq!(rows.len(), 10);
        // Running text, or a drawing sheet's few numerals: no list.
        assert!(sign_list(&page[..5]).is_none());
    }
}
