//! Program code in born-digital documents (docs/NPL.md §7 step 7): listings set in a
//! monospace font (the XML schemas of ISO standards, code in papers). Their lines are kept
//! as they are — breaks and indentation — in a `[[code]]` block (a fenced block in
//! Markdown), not joined into paragraphs. Pure; OCR'd pages have no font and are left alone.

use crate::pipeline::ocr::Line;

/// Share of a line's characters in monospace words for it to be code (an identifier set in
/// monospace inside a sentence is not: `constrain_set3_flag shall all be set to 0.`).
const MONO_SHARE: f32 = 0.8;

/// 3: a monospace code line; 2: a syntax line in an ordinary font; 0: not code. A
/// contents entry (dot leaders) is never code.
fn code_kind(l: &Line, syntax_tables: bool, mono_counts: bool) -> u8 {
    let text = l.text();
    if text.contains("....") {
        return 0;
    }
    let chars = |w: &&crate::pipeline::ocr::Word| w.text.chars().count();
    let all: usize = l.words.iter().map(|w| chars(&w)).sum();
    let mono: usize = l
        .words
        .iter()
        .filter(|w| w.style.mono)
        .map(|w| chars(&w))
        .sum();
    if mono_counts && all > 0 && mono as f32 >= MONO_SHARE * all as f32 {
        3
    } else if syntax_tables && syntax(&text) {
        2
    } else {
        0
    }
}

/// A short statement (`avatar();`, `numBands;`): code only beside other code — alone it may
/// be a claim element (`a display (151);`). Not a clause ending a claim (`…entspricht;`).
fn statement(l: &Line) -> bool {
    let t = l.text();
    let t = t.trim();
    let n = t.split_whitespace().count();
    t.ends_with(';') && n <= 3 && (n == 1 || t.contains(['(', '=']))
}

/// Mnemonics of bitstream syntax tables in MPEG/ITU standards (`avatarCount 16 uimsbf`).
const MNEMONICS: &[&str] = &[
    "uimsbf", "uilsbf", "bslbf", "simsbf", "tcimsbf", "vlclbf", "rpchof", "ue(v)", "se(v)",
    "ae(v)", "me(v)", "te(v)",
];

/// A line of syntax set in an ordinary font: C-like control (`for (i = 0; …) {`, `if (`,
/// `else`, a lone brace, a line ending with `{`) or a bitstream syntax row with its
/// mnemonic. Standards print their syntax tables this way.
fn syntax(text: &str) -> bool {
    let t = text.trim();
    let first = t.split_whitespace().next().unwrap_or("");
    let control = ["for", "if", "while", "switch"].iter().any(|k| {
        t.strip_prefix(k)
            .is_some_and(|r| r.trim_start().starts_with('('))
    }) || first == "else"
        || first == "}" && t.len() <= 12
        || t == "{"
        || t.ends_with('{');
    let mnemonic = t.split_whitespace().any(|w| {
        let w = w.trim_end_matches([',', ';']);
        MNEMONICS.contains(&w)
            || ["f(", "u(", "i(", "b("].iter().any(|p| {
                w.strip_prefix(p)
                    .and_then(|r| r.strip_suffix(')'))
                    .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
            })
    });
    // A syntax table's header row.
    // A syntax table's header row: `Syntax … No. of bits … Mnemonic` (not a contents
    // entry that names a descriptor).
    let words: Vec<&str> = t.split_whitespace().collect();
    let header =
        words.contains(&"Mnemonic") || words.contains(&"Descriptor") && words.contains(&"Syntax");
    // The name of a syntax structure on its own line (`avatar()`, `RAPInfo( )`).
    let name = t.replace(' ', "").strip_suffix("()").is_some_and(|n| {
        !n.is_empty()
            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && n.starts_with(|c: char| c.is_ascii_alphabetic())
    });
    control || mnemonic || header || name
}

/// Whether monospace marks code in a document: unless most of its words are monospace.
pub fn mono_marks_code<'a>(words: impl Iterator<Item = &'a crate::pipeline::ocr::Word>) -> bool {
    let (mut mono, mut all) = (0usize, 0usize);
    for w in words {
        all += 1;
        mono += usize::from(w.style.mono);
    }
    2 * mono < all.max(1)
}

/// Code punctuation: a single monospace line counts as code only with some.
fn punctuated(l: &Line) -> bool {
    l.text()
        .contains(['{', '}', ';', '<', '>', '=', '(', ')', '[', ']'])
}

/// The code regions of a page, in reading order across blocks: runs of monospace lines,
/// at least two, or one with code punctuation. `region[b][l]` is the region of line `l` of
/// block `b`.
/// `syntax_tables`: also syntax set in ordinary fonts (standards; not patents, whose claims
/// can look like statements).
/// `mono_counts`: monospace marks code (false in a document set mostly in a monospace
/// font, such as a German utility model in Courier: `mono_marks_code`).
pub fn regions(
    page: &[&[Line]],
    syntax_tables: bool,
    mono_counts: bool,
) -> Vec<Vec<Option<usize>>> {
    // Per line: 2 code, 1 a statement (code only beside code), 0 not code.
    let flat: Vec<(usize, usize, u8)> = page
        .iter()
        .enumerate()
        .flat_map(|(b, lines)| {
            lines.iter().enumerate().map(move |(i, l)| {
                (
                    b,
                    i,
                    match code_kind(l, syntax_tables, mono_counts) {
                        0 => u8::from(statement(l)),
                        k => k,
                    },
                )
            })
        })
        .collect();
    let mut region: Vec<Vec<Option<usize>>> = page.iter().map(|b| vec![None; b.len()]).collect();
    let mut next = 0;
    let mut i = 0;
    while i < flat.len() {
        if flat[i].2 == 0 {
            i += 1;
            continue;
        }
        let start = i;
        while i < flat.len() && flat[i].2 > 0 {
            i += 1;
        }
        let run = &flat[start..i];
        // Monospace code: two lines, or one with code punctuation. Syntax in an ordinary
        // font: a syntax line and one more line, or one of two tokens or more with code
        // punctuation (`if (x >= y) {`, `} else {`); a lone `}` or `Malloc()` in a book's
        // text is not a listing.
        let mono: Vec<&(usize, usize, u8)> = run.iter().filter(|r| r.2 == 3).collect();
        let syntax = run.iter().filter(|r| r.2 == 2).count();
        let ok = match mono.as_slice() {
            [] => {
                let line = &page[run[0].0][run[0].1];
                let lone = run.len() == 1 && line.words.len() >= 2 && punctuated(line);
                syntax >= 1 && (run.len() >= 2 || lone)
            }
            [one] => run.len() >= 2 || punctuated(&page[one.0][one.1]),
            _ => true,
        };
        if ok {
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
                    ..Default::default()
                },
            });
            x += w + 10.0;
        }
        Line { words }
    }

    #[test]
    fn syntax_tables_in_ordinary_fonts() {
        for t in [
            "for (i = 0; i < avatarCount; i++) {",
            "if (type == 0) {",
            "}",
            "avatarCount 16 uilsbf",
            "nal_unit_type u(6)",
            "else",
            "avatar()",
            "Syntax No. of bits Mnemonic",
        ] {
            assert!(syntax(t), "{t}");
        }
        for t in [
            "The encoder can output two types of file formats.",
            "if the device supports it, the value is set to 1.",
            "for example (see Figure 3) the bands are",
            "Set of values {0, 1}",
            "as in the previous clause; see also",
            "tungsmodus entspricht;",
        ] {
            assert!(!syntax(t), "{t}");
        }
    }

    #[test]
    fn statements_only_beside_code() {
        let claim = vec![line("a display (151);", 0, false)];
        let table = vec![
            line("for (i = 0; i < n; i++) {", 0, false),
            line("avatar();", 2, false),
            line("}", 0, false),
        ];
        let prose = vec![line("The syntax of the box is as follows.", 0, false)];
        let page: Vec<&[Line]> = vec![&claim, &prose, &table];
        let r = regions(&page, true, true);
        assert_eq!(r[0], vec![None]);
        assert_eq!(r[2], vec![Some(0); 3]);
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
        let r = regions(&page, true, true);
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
