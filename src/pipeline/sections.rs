//! Headings of non-patent literature (NPL, docs/NPL.md): numbered sections (`2.1`, `II.B`,
//! `A.`), the abstract, keywords and the references (bibliography), tagged so that readers,
//! LLMs above all, know what a passage is: `[[section 2.1]]`, `[[abstract]]`,
//! `[[keywords]]`, `[[references]]` (cited works, whose words are not the document's own
//! content). Pure; born-digital headings are found by their font (bold or larger than the
//! body), OCR'd ones by stricter text rules.

use crate::pipeline::ocr::Line;

/// What a heading introduces.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// A section, with its number as printed (`2.1`, `II`, `B`), if numbered.
    Section(Option<String>),
    Abstract,
    Keywords,
    References,
    /// A table of contents: its entries are not the document's text.
    Contents,
}

/// What a line looks like, for `heading`.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    /// The text has a font (born-digital); otherwise OCR'd.
    pub styled: bool,
    /// All words bold.
    pub bold: bool,
    /// Font size of its largest word, points.
    pub size: f32,
    /// The page's body text size, points.
    pub body: f32,
}

/// Longest heading line, in words.
const MAX_WORDS: usize = 14;

/// Unnumbered heading words, lowercase, and what they introduce.
const NAMED: &[(&str, Option<Kind>)] = &[
    ("abstract", Some(Kind::Abstract)),
    ("keywords", Some(Kind::Keywords)),
    ("key words", Some(Kind::Keywords)),
    ("index terms", Some(Kind::Keywords)),
    ("author keywords", Some(Kind::Keywords)),
    ("contents", Some(Kind::Contents)),
    ("table of contents", Some(Kind::Contents)),
    ("references", Some(Kind::References)),
    ("bibliography", Some(Kind::References)),
    ("literature cited", Some(Kind::References)),
    ("works cited", Some(Kind::References)),
    ("introduction", None),
    ("conclusion", None),
    ("conclusions", None),
    ("discussion", None),
    ("acknowledgment", None),
    ("acknowledgments", None),
    ("acknowledgement", None),
    ("acknowledgements", None),
    ("related work", None),
];

/// A section number as printed, without its final dot: `1`, `2.1`, `2.3.1`, `II`, `B`.
pub fn section_number(token: &str) -> Option<String> {
    let t = token.strip_suffix('.').unwrap_or(token);
    let parts: Vec<&str> = t.split('.').collect();
    let decimal = parts.len() <= 5
        && parts
            .iter()
            .all(|p| (1..=2).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit()))
        && !t.starts_with('0');
    // Roman numerals and capital letters need the dot (`II.`, `B.`): bare, they are words.
    let roman = token.ends_with('.')
        && parts.len() == 1
        && t.len() <= 5
        && t.chars().all(|c| "IVXL".contains(c));
    let letter = token.ends_with('.')
        && parts.len() == 1
        && t.len() == 1
        && t.chars().all(|c| c.is_ascii_uppercase());
    (!t.is_empty() && (decimal || roman || letter)).then(|| t.to_string())
}

/// The named heading a text is (`References`, `6. REFERENCES`), and its number.
fn named(text: &str) -> Option<(Option<String>, Option<Kind>)> {
    let mut rest = text.trim();
    let first = rest.split_whitespace().next()?;
    let number = section_number(first);
    if number.is_some() {
        rest = rest[first.len()..].trim_start();
    }
    let rest = rest
        .trim_end_matches([':', '.', '—', '-'])
        .trim()
        .to_lowercase();
    NAMED
        .iter()
        .find(|(w, _)| *w == rest)
        .map(|(_, k)| (number, k.clone()))
}

/// Whether a line (or the lines of one heading, joined) is a heading, and of what.
pub fn heading(text: &str, look: Look) -> Option<Kind> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() || words.len() > MAX_WORDS || text.trim_end().ends_with([',', ';']) {
        return None;
    }
    // A contents entry: dot leaders to a page number (`1 Scope ........ 1`).
    if text.contains("....") || text.contains(". . . .") {
        return None;
    }
    let numbered = section_number(words[0])
        .filter(|_| words.len() >= 2 && words[1].starts_with(|c: char| c.is_uppercase()));
    let kind = |number: Option<String>, k: Option<Kind>| k.unwrap_or(Kind::Section(number));
    let emphasised = look.styled && (look.bold || look.size >= look.body + 1.0);
    if emphasised {
        if let Some((n, k)) = named(text) {
            return Some(kind(n, k));
        }
        if numbered.is_some() {
            return numbered.map(|n| Kind::Section(Some(n)));
        }
    }
    // Born-digital, plain or italic (MDPI subsections): a multi-level number (`3.2.`), a
    // short title without a full stop and without numbers (not a table row).
    let multi = words[0].trim_end_matches('.').contains('.');
    let titled = words.len() <= 10
        && !text.trim_end().ends_with('.')
        && !words[1..]
            .iter()
            .any(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()));
    if look.styled && multi && titled && numbered.is_some() {
        return numbered.map(|n| Kind::Section(Some(n)));
    }
    // Otherwise (OCR'd, or born-digital in small capitals at body size): a named heading
    // alone on its line, capitalised, or a dotted number and an all-capitals title.
    let upper = text
        .chars()
        .filter(|c| c.is_alphabetic())
        .all(char::is_uppercase);
    if let Some((n, k)) =
        named(text).filter(|_| words[0].starts_with(char::is_uppercase) && (!look.styled || upper))
    {
        return Some(kind(n, k));
    }
    let caps = words[1..].iter().all(|w| {
        let letters: Vec<char> = w.chars().filter(|c| c.is_alphabetic()).collect();
        letters.iter().all(|c| c.is_uppercase())
    }) && words[1..]
        .iter()
        .any(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 3);
    // The number with a dot (`1.`, `2.1`, `II.`): a bare `13` before capitals is a figure
    // label (`13 INTERNET MODULE`); no OCR debris.
    let dotted = words[0].contains('.');
    let clean = !text.contains(['|', '!', '_']);
    numbered
        .filter(|_| caps && dotted && clean)
        .map(|n| Kind::Section(Some(n)))
}

/// The heading runs among a block's lines (`first..=last`, kind); `body`: the page's body
/// text size (0 for OCR'd text). A born-digital heading may wrap: following bold lines that
/// keep it a heading join it (`3. INTEGRATION OF … NMF` / `FRAMEWORK`).
pub fn headings(lines: &[Line], body: f32) -> Vec<(usize, usize, Kind)> {
    let look = |l: &Line| Look {
        styled: l.words.iter().any(|w| w.style.size > 0.0),
        bold: !l.words.is_empty() && l.words.iter().all(|w| w.style.bold),
        size: l.words.iter().map(|w| w.style.size).fold(0.0, f32::max),
        body,
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let mut text = lines[i].text();
        let Some(mut kind) = heading(&text, look(&lines[i])) else {
            i += 1;
            continue;
        };
        let first = i;
        while let Some(next) = lines.get(i + 1) {
            let l = look(next);
            let joined = format!("{text} {}", next.text());
            let starts_own = heading(&next.text(), l).is_some();
            match heading(&joined, l) {
                Some(k) if l.styled && l.bold && !starts_own => {
                    (text, kind) = (joined, k);
                    i += 1;
                }
                _ => break,
            }
        }
        out.push((first, i, kind));
        i += 1;
    }
    out
}

/// Whether a paragraph is the stamp the EPO adds to non-patent literature: `XP-002464573`
/// (scans) or `server date 20100827; downloaded by EPO on 20190807` (standards).
pub fn epo_stamp(paragraph: &str) -> bool {
    let t = paragraph.trim();
    let xp = t
        .strip_prefix("XP")
        .map(|r| r.trim_start_matches(['-', ' ']))
        .is_some_and(|n| (6..=9).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()));
    xp || t.starts_with("server date") && t.contains("downloaded by EPO")
}

/// A label that starts a paragraph (`Abstract—Ultrasonic…`, `Abstract: This paper…`,
/// `Keywords: assembly…`, `Index Terms— …`, `References 1. Chiacchio…`), for headings run
/// into their text.
pub fn run_in(paragraph: &str) -> Option<Kind> {
    let t = paragraph.trim_start();
    let lower = t.to_lowercase();
    for (word, kind) in NAMED {
        let Some(k) = kind else { continue };
        if !lower.starts_with(word) {
            continue;
        }
        let after = &t[word.len()..];
        // A separator, or (abstract, keywords) a capitalised next word; the references only
        // before a first entry (`[1]`, `1.`), as "References to …" can begin a sentence.
        let sep = after.starts_with([':', '—', '–']) || after.starts_with(" —");
        // `Abstract- The goal…`, `Abstract. The following…` (LNCS).
        let sep = sep
            || matches!(k, Kind::Abstract | Kind::Keywords)
                && (after.starts_with("- ") || after.starts_with(". "));
        let next = after.trim_start_matches([':', '—', '–', '-', ' ']);
        let ok = match k {
            Kind::References => {
                sep && !next.is_empty()
                    || next.starts_with('[')
                    || next.split_whitespace().next().is_some_and(|w| {
                        w.strip_suffix('.')
                            .is_some_and(|n| n.parse::<u32>() == Ok(1))
                    })
            }
            _ => sep || next.starts_with(|c: char| c.is_uppercase()) && after.starts_with(' '),
        };
        if ok {
            return Some(k.clone());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOLD: Look = Look {
        styled: true,
        bold: true,
        size: 10.0,
        body: 10.0,
    };
    const PLAIN: Look = Look {
        bold: false,
        ..BOLD
    };
    const OCR: Look = Look {
        styled: false,
        bold: false,
        size: 0.0,
        body: 0.0,
    };

    fn section(n: &str) -> Option<Kind> {
        Some(Kind::Section(Some(n.into())))
    }

    #[test]
    fn numbers() {
        for (t, n) in [
            ("1", "1"),
            ("2.1.", "2.1"),
            ("2.3.1", "2.3.1"),
            ("II.", "II"),
            ("B.", "B"),
        ] {
            assert_eq!(section_number(t).as_deref(), Some(n), "{t}");
        }
        for t in ["II", "B", "0.5", "123", "1.2.3.4.5.6", "a.", "."] {
            assert_eq!(section_number(t), None, "{t}");
        }
    }

    #[test]
    fn born_digital_headings_by_font() {
        assert_eq!(heading("2.1. Signal Capture", BOLD), section("2.1"));
        assert_eq!(heading("II. RELATED WORK", BOLD), section("II"));
        assert_eq!(
            heading("A. LAYOUT AND INTERACTION DESIGN", BOLD),
            section("A")
        );
        assert_eq!(heading("ABSTRACT", BOLD), Some(Kind::Abstract));
        assert_eq!(heading("6. REFERENCES", BOLD), Some(Kind::References));
        assert_eq!(heading("Acknowledgements", BOLD), Some(Kind::Section(None)));
        // Not bold: a numbered list item; bold but no number: a caption or emphasis.
        assert_eq!(heading("1. Chiacchio, F.; Petropoulos, G.", PLAIN), None);
        assert_eq!(heading("FIGURE 1. A storyboard", BOLD), None);
        // Small capitals at body size (IEEE conferences): a dotted number and capitals.
        assert_eq!(heading("III. POWER HOPPING METHOD", PLAIN), section("III"));
        assert_eq!(heading("REFERENCES", PLAIN), Some(Kind::References));
        assert_eq!(heading("Introduction", PLAIN), None);
        // Italic subsections: a multi-level number and a short title.
        assert_eq!(heading("3.2. Algorithm Design", PLAIN), section("3.2"));
        assert_eq!(heading("1.1 Accuracy 92.3 88.1", PLAIN), None);
        assert_eq!(heading("2.1 The method works well.", PLAIN), None);
    }

    #[test]
    fn ocr_headings_by_text() {
        assert_eq!(heading("1. INTRODUCTION", OCR), section("1"));
        assert_eq!(heading("REFERENCES", OCR), Some(Kind::References));
        assert_eq!(heading("2. Related work in the field", OCR), None);
        assert_eq!(heading("1. A method comprising", OCR), None);
        assert_eq!(heading("13 INTERNET MODULE", OCR), None);
        assert_eq!(heading("conclusions.", OCR), None);
        // Contents: the heading, not its entries.
        assert_eq!(heading("Contents", BOLD), Some(Kind::Contents));
        assert_eq!(
            heading("1 Scope ............................ 7", BOLD),
            None
        );
        assert_eq!(heading("2. NTRRNET MODULE || | !", OCR), None);
    }

    #[test]
    fn epo_stamps() {
        assert!(epo_stamp("XP-002464573"));
        assert!(epo_stamp(
            "server date 20100827; downloaded by EPO on 20190807"
        ));
        assert!(!epo_stamp(
            "XP-002464573, cited in the search report, discloses"
        ));
        assert!(!epo_stamp("XP 12"));
    }

    #[test]
    fn run_in_labels() {
        assert_eq!(
            run_in("Abstract—Ultrasonic motion sensors"),
            Some(Kind::Abstract)
        );
        assert_eq!(
            run_in("Abstract: This paper presents"),
            Some(Kind::Abstract)
        );
        assert_eq!(
            run_in("Abstract We investigate the use"),
            Some(Kind::Abstract)
        );
        assert_eq!(
            run_in("Keywords: assembly assistance"),
            Some(Kind::Keywords)
        );
        assert_eq!(
            run_in("Index Terms— Nonnegative Matrix"),
            Some(Kind::Keywords)
        );
        assert_eq!(
            run_in("References 1. Chiacchio, F."),
            Some(Kind::References)
        );
        assert_eq!(run_in("References to the prior art are"), None);
        assert_eq!(run_in("Abstractly speaking"), None);
        assert_eq!(run_in("Abstract- The goal of"), Some(Kind::Abstract));
        assert_eq!(
            run_in("Abstract. The following paper"),
            Some(Kind::Abstract)
        );
    }
}
