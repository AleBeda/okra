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
fn code_kind(l: &Line, syntax_tables: bool, mono_counts: bool, notation: bool) -> u8 {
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
    } else if (syntax_tables && syntax(&text)) || (notation && data(&text)) {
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

/// A line of data notation, in any document (PLAN 24: a patent's JSON and XML listings,
/// EP 21798680): a JSON member (`"type": "object",`), brackets alone (`},`, `] }`; OCR reads
/// `]` as `1`: `} 1,`), or an XML tag (`<xs:element name="a">`, `</xs:sequence>`).
fn data(text: &str) -> bool {
    let t = text.trim();
    // The key's closing quote may be misread (`"properties™: {`).
    let quotes = ['"', '“', '”'];
    // Its value JSON too: nothing yet, a string, an object, an array (`[` read `|`), a number
    // (`0` read `O`) or a literal (not prose quoting a term, `“di-substituted”: R—CH—CH—R;`).
    let value = |v: &str| {
        let v = v.trim();
        v.is_empty()
            || v.starts_with(['"', '“', '”', '{', '[', '|', '-'])
            || v.trim_end_matches(',') == "O"
            || v.starts_with(|c: char| c.is_ascii_digit())
            || ["true", "false", "null"].iter().any(|l| v.starts_with(l))
    };
    let member = t.strip_prefix(quotes).is_some_and(|r| {
        r.split_once(':').is_some_and(|(key, v)| {
            let key = key.trim_end();
            key.len() <= 40 && key.ends_with(['"', '“', '”', '™']) && value(v)
        })
    });
    // An object on one line (`{ "enum": [ 1 ], "linear": "linear interpolation."},`).
    let inline =
        t.starts_with(['{', '[']) && ["\":", "\" :", "”:", "” :"].iter().any(|m| t.contains(m));
    let brackets = bare_brackets(t);
    // A string alone (`"shapeType"`, `"teapot.bin",`).
    let string = t.trim_end_matches(',').len() >= 3
        && t.trim_end_matches(',').starts_with(quotes)
        && t.trim_end_matches(',').ends_with(quotes)
        && !t.contains(' ');
    // A tag's words beyond its name are attributes (not a heading in angle brackets,
    // `<Tooth brushing jelly prescription>`).
    let tag = t.starts_with('<')
        && t.ends_with('>')
        && t[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '?')
        && (!t.contains(' ') || t.contains('='));
    member || inline || brackets || string || tag
}

/// A line of closing or opening brackets alone (`},`, `]`, `} 1,`): notation inside a
/// listing, but no listing by itself (a block diagram's frame read as `]`).
fn bare_brackets(t: &str) -> bool {
    !t.is_empty() && t.contains(['{', '}', '[', ']']) && t.chars().all(|c| "{}[],1 '’`".contains(c))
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
/// `notation`: also JSON and XML in ordinary fonts (`data`; not in office documents).
pub fn regions(
    page: &[&[Line]],
    syntax_tables: bool,
    mono_counts: bool,
    notation: bool,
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
                    match code_kind(l, syntax_tables, mono_counts, notation) {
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
                // More than brackets: a key, a string, a tag or a statement (but a syntax
                // table's closing brackets on the next page are code: XP 30303268).
                let more = syntax_tables
                    || run
                        .iter()
                        .any(|r| r.2 == 2 && !bare_brackets(page[r.0][r.1].text().trim()));
                syntax >= 1 && more && (run.len() >= 2 || lone)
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
    // A listing of data notation runs on over up to three lines OCR garbled or a string
    // wrapped (`}'`, `n type ". "number" ,`, `effect. Diameter of the sphere …`): between
    // two notation lines of code regions, they join one region.
    if notation {
        let at = |region: &[Vec<Option<usize>>], k: usize| region[flat[k].0][flat[k].1];
        let note = |k: usize| data(&page[flat[k].0][flat[k].1].text());
        let mut k = 0;
        while k < flat.len() {
            let Some(r) = at(&region, k) else {
                k += 1;
                continue;
            };
            // The next line in a region or of notation, three lines on at most.
            let next =
                (k + 1..flat.len().min(k + 4)).find(|&j| at(&region, j).is_some() || note(j));
            // Not across a caption (`Table 5`, read `Table S`) or the text (`Table 6
            // illustrates …`; a sentence's first line, `EXAMPLE 2 This example shows …`; an
            // introduction, `with:`): a wrapped string holds a quote, or the line before it
            // leaves one open (`"gltf_detailedDescription": "The index of an accessor`).
            let quotes = |j: usize| {
                let t = page[flat[j].0][flat[j].1].text();
                t.chars().filter(|c| ['"', '“', '”'].contains(c)).count()
            };
            let prose = |j: usize| {
                let t = page[flat[j].0][flat[j].1].text();
                let words: Vec<&str> = t.split_whitespace().collect();
                let caption = words.len() <= 3
                    && ["Table", "TABLE", "Fig.", "FIG.", "Figure"].contains(&words[0]);
                let open = j > 0 && quotes(j - 1) % 2 == 1;
                // Words, not a key garbled into letters (`n typell H n int n ’`).
                let real = words
                    .iter()
                    .filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 2)
                    .count();
                let text = quotes(j) == 0 && !open && (real >= 5 || t.trim_end().ends_with(':'));
                words.is_empty() || caption || text
            };
            let bridged = |j: usize| (k + 1..j).all(|i| !prose(i));
            if let Some(next) =
                next.filter(|&j| note(k) && note(j) && at(&region, j) != Some(r) && bridged(j))
            {
                for j in k + 1..next {
                    region[flat[j].0][flat[j].1] = Some(r);
                }
                match at(&region, next) {
                    Some(other) => {
                        for (b, l, _) in &flat[next..] {
                            if region[*b][*l] == Some(other) {
                                region[*b][*l] = Some(r);
                            }
                        }
                    }
                    // A closing bracket alone (`]`): no region of its own.
                    None => region[flat[next].0][flat[next].1] = Some(r),
                }
            }
            k += 1;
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
    fn data_notation_in_any_document() {
        for t in [
            "\"type\": \"object\",",
            "“description”: \"A haptic object.\",",
            "\"$schema\" : \"http://json-schema.org/draft-04/schema\",",
            "},",
            "} 1,",
            "]",
            "}’",
            "\"properties™: {",
            "\"shapeType\"",
            "\"minimum\":  O,",
            "\"anyOf\":  |",
            "{ \"enum\" [ 1 ], \"linear\": \"linear interpolation.\"},",
            "<xs:element name=\"a\" type=\"xs:string\"/>",
            "</xs:sequence>",
        ] {
            assert!(data(t), "{t}");
        }
        for t in [
            "\"a display\" means a screen: see claim 1",
            "1, 2 and 3",
            "<100 nm",
            "the value [mm] of the gap",
            "“di-substituted”: R—CH—CH—R;",
            "A haptic object.",
            "<Tooth brushing jelly prescription>",
        ] {
            assert!(!data(t), "{t}");
        }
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
        let r = regions(&page, true, true, true);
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
        let r = regions(&page, true, true, true);
        assert_eq!(r[1], vec![Some(0); 4]);
        assert_eq!((r[0][0], r[2][0]), (None, None));
        // Two listings parted by a sentence on two lines (XP 30277541): not one region.
        let first = vec![line("</Bitstream>", 0, true)];
        let sentence = vec![
            line(
                "EXAMPLE 2 This example shows an example of BSD with XML",
                0,
                false,
            ),
            line("streaming instructions attributes.", 0, false),
        ];
        let second = vec![
            line("<?xml version=\"1.0\" ?>", 0, true),
            line("<Bitstream>", 0, true),
        ];
        let page: Vec<&[Line]> = vec![&first, &sentence, &second];
        let r = regions(&page, false, true, true);
        assert_eq!(r[1], vec![None, None]);
        assert_ne!(r[0][0], r[2][0]);
        // A string wrapped over a line without quotes (EP 21798680), and a key garbled into
        // letters: one region.
        let member = vec![
            line("\"index\": {", 0, false),
            line(
                "\"description\": \"The index of an accessor containing",
                0,
                false,
            ),
        ];
        let wrapped = vec![
            line(
                "the data. That accessor must have componentType ‘FLOAT' and",
                0,
                false,
            ),
            line("must respect the WAV format.\"", 0, false),
        ];
        let close = vec![
            line("},", 0, false),
            line("\"lod\": {", 0, false),
            line("n typell H n int n ’", 0, false),
            line("\"description\": \"Number of details\",", 0, false),
        ];
        let page: Vec<&[Line]> = vec![&member, &wrapped, &close];
        let r = regions(&page, false, false, true);
        assert_eq!(r[1], vec![r[0][0]; 2]);
        assert_eq!(r[2], vec![r[0][0]; 4]);
        assert!(r[0][0].is_some() && r[0][1] == r[0][0]);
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
