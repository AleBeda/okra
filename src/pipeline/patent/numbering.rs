//! Paragraph and claim numbering as a sanity check (owner: double-check when paragraph or
//! claim numbers have gaps). Numbering runs 1…N by rule, so a number missing between its
//! neighbours, one occurring twice or one lower than the one before points at text okra lost
//! or misplaced. `damaged_label` recognises a paragraph number OCR misread inside a paragraph
//! (`.0177]` for `[0177]`), where the text pass then starts the paragraph again; `check`
//! reports what is still wrong in the finished text.

use crate::compare::structure::{Sequence, okra_claims, sequence, sets};
use crate::pipeline::ocr::PageText;

/// A paragraph label at the start of `text`: its number and digit count. The forms
/// `paranum::is_paragraph_number` knows (`[0012]`, WO-style `[48]`, `【0001】` with full-width
/// digits too), and `(0012)` with four or five digits and a leading zero (`(1302)` is a
/// reference numeral).
pub fn label(text: &str) -> Option<(u32, usize)> {
    let token = text.split_whitespace().next()?;
    // A label with text right after it (`[0118][第4実施形態]`).
    let token = match token.find([']', '】', ')']) {
        Some(i) => &token[..i + token[i..].chars().next()?.len_utf8()],
        None => token,
    };
    let digits: String = token
        .chars()
        .filter_map(|c| {
            c.to_digit(10)
                .or_else(|| ('０'..='９').contains(&c).then(|| c as u32 - '０' as u32))
        })
        .map(|d| char::from_digit(d, 10).unwrap())
        .collect();
    let paren = token.starts_with('(')
        && token.ends_with(')')
        && token.chars().count() == digits.len() + 2
        && (4..=5).contains(&digits.len())
        && digits.starts_with('0');
    (super::paranum::is_paragraph_number(token) || paren)
        .then(|| digits.parse().ok().map(|n| (n, digits.len())))
        .flatten()
}

/// Whether a line starts with a paragraph number that has its text right after it, without a
/// space (`[0042]S301`, `【0003】炉壁`): four or five digits, and no citation (`[0016], …`,
/// `[0123]-[0125]`).
pub fn glued_label(token: &str) -> bool {
    let Some(close) = token.find([']', '】']) else {
        return false;
    };
    let rest = &token[close..];
    let next = rest.chars().nth(1);
    token.starts_with(['[', '【'])
        && label(token).is_some_and(|(n, width)| n > 0 && width >= 4)
        && next.is_some_and(|c| !",.;:)]、。，；".contains(c))
        && !rest.contains("-[")
        && !rest.contains("–[")
}

/// Chinese, Japanese or Korean text.
pub fn cjk(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF)
}

/// A paragraph number at a line's start as OCR misread its brackets or its zeros, written as
/// printed: `(0096]`, `[0017}`, `{0043]`, `|0008]`, `[0026)]`, `[(0001]`, `[o012]`, and with an
/// opening bracket alone before CJK text (`[0007また`). `{0012}` counts only with `braces` (it
/// can be a crystal plane), `(0012)` never. `None` if nothing is to be repaired.
pub fn mended_label(token: &str, braces: bool) -> Option<String> {
    let zeros = |c: char| if "oO".contains(c) { '0' } else { c };
    let rest = token.trim_start_matches(['[', '(', '{', '|', '【']);
    let open = &token[..token.len() - rest.len()];
    let digits: String = rest
        .chars()
        .map(zeros)
        .take_while(char::is_ascii_digit)
        .collect();
    // One byte each, misread or not.
    let after = &rest[digits.len()..];
    let text = after.trim_start_matches([']', ')', '}', '|', '】']);
    let close = &after[..after.len() - text.len()];
    let square = |s: &str| s.contains(['[', ']', '【', '】']);
    let brackets = match (open.chars().count(), close.chars().count()) {
        (1..=2, 1..=2) => square(open) || square(close) || braces && (open, close) == ("{", "}"),
        (1, 0) => square(open) && text.starts_with(|c| cjk(c) || c == '（'),
        _ => false,
    };
    if !brackets || !(4..=6).contains(&digits.len()) || !digits.starts_with('0') {
        return None;
    }
    // Paragraphs count from 1 (`[0000], [XO00]`: a memory's contents, US 11 962 371 B2).
    if digits.chars().all(|c| c == '0') {
        return None;
    }
    let japanese = open.contains('【') || close.contains('】');
    let (o, c) = if japanese { ("【", "】") } else { ("[", "]") };
    let mended = format!("{o}{digits}{c}{text}");
    (mended != token).then_some(mended)
}

/// Paragraph numbers mended at the start of a page's lines (`mended_label`); returns how many.
pub fn mend_labels(page: &mut PageText) -> usize {
    // `{0012}` is a paragraph number beside others: another one close to it on the page.
    let number = |t: &str| {
        let t = mended_label(t, true).unwrap_or_else(|| t.to_string());
        label(&t).filter(|(_, width)| *width >= 4).map(|(n, _)| n)
    };
    let starts: Vec<u32> = page
        .lines()
        .filter_map(|l| number(&l.words.first()?.text))
        .collect();
    let mut mended = 0;
    // A citation broken in its brackets (`(paragraphs [0301] and` / `[0302))`) is no number.
    let mut cited = false;
    for l in page.lines_mut() {
        let text = l.text();
        let within = cited;
        cited = text.matches('(').count() > text.matches(')').count();
        let Some(w) = l.words.first_mut().filter(|_| !within) else {
            continue;
        };
        let near =
            number(&w.text).is_some_and(|n| starts.iter().any(|&m| m != n && m.abs_diff(n) <= 10));
        if let Some(t) = mended_label(&w.text, near) {
            w.text = t;
            mended += 1;
        }
    }
    mended
}

/// `bare_label` of a paragraph's first word, also with CJK text right after it
/// (`0045バンドパス`): the label's length in the word, its number and its width.
pub fn bare_start(token: &str) -> Option<(usize, u32, usize)> {
    let end = token.find(|c| cjk(c) || c == '（').unwrap_or(token.len());
    bare_label(&token[..end]).map(|(n, width)| (end, n, width))
}

/// A paragraph number that lost one or both brackets at a paragraph's start (`0096`,
/// `[0102`, `0103]`): four or five digits with a leading zero. Its number and width.
pub fn bare_label(token: &str) -> Option<(u32, usize)> {
    let t = token
        .trim_start_matches(['[', '【'])
        .trim_end_matches([']', '】']);
    let ok = (4..=5).contains(&t.len())
        && t.starts_with('0')
        && t.bytes().all(|b| b.is_ascii_digit())
        && label(token).is_none();
    ok.then(|| (t.parse().unwrap(), t.len()))
}

/// True if `token` is paragraph number `k` (written with `width` digits) as OCR may misread
/// its brackets: the digits exact, at least one bracket-like mark on either side, nothing
/// else (`.0177]`, `[0177.`, `|0177]`, `0177]`, `(0177]`), or only the opening bracket
/// (`[0097 第2実施形態]`: number and headline in one bracket).
pub fn damaged_label(token: &str, k: u32, width: usize) -> bool {
    if token.strip_prefix(['[', '【', '{']) == Some(&format!("{k:0width$}")[..]) {
        return true;
    }
    let digits = format!("{k:0width$}");
    let Some(at) = token.find(&digits) else {
        return false;
    };
    let (before, after) = (&token[..at], &token[at + digits.len()..]);
    let marks = |s: &str| s.chars().count() <= 1 && s.chars().all(|c| "[(.|lI1]):{}".contains(c));
    marks(before)
        && marks(after)
        && !(before.is_empty() && after.is_empty())
        // Not a decimal (`.0177` in `0.0177`) nor a plain number in a sentence.
        && !after.is_empty()
}

/// The paragraph numbers of okra's text, in order: a label at the start of a line, after
/// okra's markers (`[[page 30]] [00207] …`, in Markdown `` `[[page 30]]` [00207] ``). A
/// front-page field (`[[INID 21]] [21] Appl. No.`) is no paragraph.
pub fn paragraph_numbers(text: &str) -> Vec<u32> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut t = line.trim_start();
        let mut inid = false;
        loop {
            let s = t.trim_start_matches('`');
            match s
                .strip_prefix("[[")
                .and_then(|r| r.find("]]").map(|i| (r.starts_with("INID "), &r[i + 2..])))
            {
                Some((field, rest)) => {
                    inid |= field;
                    t = rest.trim_start_matches('`').trim_start();
                }
                None => break,
            }
        }
        if inid {
            continue;
        }
        if let Some((n, _)) = label(t) {
            out.push(n);
        }
    }
    out
}

/// What is wrong with the numbering of okra's `text`, one line each (empty if nothing):
/// paragraph numbers missing, doubled or out of order, and the same per claim set.
pub fn check(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let paragraphs = sequence(&paragraph_numbers(text));
    if paragraphs.count >= 2
        && let Some(s) = describe(&paragraphs)
    {
        out.push(format!("paragraph numbers: {s}"));
    }
    let claims = sets(&okra_claims(text));
    for (i, set) in claims.iter().enumerate() {
        if let Some(s) = describe(&sequence(set)) {
            let which = if claims.len() > 1 {
                format!("claims (set {})", i + 1)
            } else {
                "claims".to_string()
            };
            out.push(format!("{which}: {s}"));
        }
    }
    // A sequence listing's rows, numbers and codons (PLAN 38).
    out.extend(crate::pipeline::content::sequences::check(text));
    out
}

/// `0206, 0229–0230 missing; 0036 twice; 2 out of order`, or `None` when all is well.
fn describe(s: &Sequence) -> Option<String> {
    let mut parts = Vec::new();
    if !s.missing.is_empty() {
        parts.push(format!("{} missing", ranges(&s.missing)));
    }
    if !s.duplicates.is_empty() {
        parts.push(format!("{} twice", ranges(&s.duplicates)));
    }
    if s.out_of_order > 0 {
        parts.push(format!("{} out of order", s.out_of_order));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// `3, 5–7, 12` (at most 12 ranges, then `…`).
fn ranges(n: &[u32]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < n.len() {
        let mut j = i;
        while j + 1 < n.len() && n[j + 1] == n[j] + 1 {
            j += 1;
        }
        out.push(if j > i {
            format!("{}–{}", n[i], n[j])
        } else {
            n[i].to_string()
        });
        i = j + 1;
    }
    if out.len() > 12 {
        out.truncate(12);
        out.push("…".into());
    }
    out.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_damaged_labels() {
        assert_eq!(label("[0012] text"), Some((12, 4)));
        assert_eq!(label("[00395] text"), Some((395, 5)));
        assert_eq!(label("(1302), the DPS"), None);
        assert!(damaged_label(".0177]", 177, 4));
        assert!(damaged_label("[0177.", 177, 4));
        assert!(damaged_label("0177]", 177, 4));
        assert!(!damaged_label("0177", 177, 4));
        assert!(!damaged_label("0.0177", 177, 4));
        assert!(!damaged_label(".0177]", 177, 5));
        assert!(!damaged_label("[0178]", 177, 4));
        assert!(damaged_label("[0097", 97, 4));
        assert!(damaged_label("{0043}", 43, 4) && damaged_label("{0061", 61, 4));
        assert_eq!(label("[0118][第4実施形態] 図"), Some((118, 4)));
        assert_eq!(bare_label("0096"), Some((96, 4)));
        assert_eq!(bare_label("[0102"), Some((102, 4)));
        assert_eq!(bare_label("[0102]"), None);
        assert_eq!(bare_label("2019"), None);
    }

    #[test]
    fn labels_mended() {
        for (read, printed) in [
            ("(0096]", "[0096]"),
            ("[0017}", "[0017]"),
            ("{0043]", "[0043]"),
            ("|0008]", "[0008]"),
            ("[0026)]", "[0026]"),
            ("[0075])", "[0075]"),
            ("[(0001]", "[0001]"),
            ("[oo070]", "[00070]"),
            ("[0007また従", "[0007]また従"),
            ("[0048（a）粘着", "[0048]（a）粘着"),
            ("[0017}As", "[0017]As"),
        ] {
            assert_eq!(
                mended_label(read, false).as_deref(),
                Some(printed),
                "{read}"
            );
        }
        for t in [
            "[0012]",
            "(0012)",
            "{0001}",
            "[0012,",
            "[12]",
            "(12]",
            "[002-12",
            "[0007a]",
            "0012",
            "【0003】炉壁",
            "[1998]",
            "[",
            "(0000]",
        ] {
            assert_eq!(mended_label(t, false), None, "{t}");
        }
        assert_eq!(mended_label("{0012}", true).as_deref(), Some("[0012]"));
        let word = |t: &str| crate::pipeline::ocr::Word {
            text: t.to_string(),
            x0: 0.0,
            y0: 0.0,
            x1: 0.0,
            y1: 0.0,
            style: Default::default(),
        };
        let line = |t: &str| crate::pipeline::ocr::Line {
            words: t.split(' ').map(word).collect(),
        };
        let mut page = PageText {
            paragraphs: vec![crate::pipeline::ocr::Paragraph {
                lines: vec![
                    line("state. (paragraphs [0301] and"),
                    line("[0302))"),
                    line("(0303] The next."),
                ],
            }],
            ..Default::default()
        };
        assert_eq!(mend_labels(&mut page), 1);
        assert_eq!(page.lines().nth(2).unwrap().words[0].text, "[0303]");
        assert!(glued_label("[0042]S301") && glued_label("【0003】炉壁"));
        assert!(!glued_label("[0042]") && !glued_label("[0016],") && !glued_label("[42]a"));
        assert!(!glued_label("[0123]-[0125];") && glued_label("[0137]-化学清洁"));
        assert_eq!(bare_start("0045バンドパス"), Some((4, 45, 4)));
        assert_eq!(bare_start("0045th"), None);
    }

    #[test]
    fn check_reports_gaps_doubles_and_order() {
        let text = "[[page 1]] [0001] a\n[0002] b\n`[[page 2]]` [0004] c\n[0004] d\n\
                    [[claim 1]] 1. x\n[[claim 2]] 2. y\n[[claim 4]] 4. z\n";
        assert_eq!(
            check(text),
            ["paragraph numbers: 3 missing; 4 twice", "claims: 3 missing"]
        );
        assert!(check("[0001] a\n[0002] b\n[[claim 1]] 1. x\n").is_empty());
    }

    #[test]
    fn front_page_fields_are_no_paragraphs() {
        // US 5 937 170's front page: bracketed INID codes, then a description without labels.
        let text = "[[page 1]] [[INID 19]] [19] United States Patent\n\
                    [[INID 21]] [21] Appl. No.: 08/804,342\n\
                    `[[INID 22]]` [22] Filed: Feb. 21, 1997\n[0001] a\n[0002] b\n";
        assert_eq!(paragraph_numbers(text), [1, 2]);
        assert!(check(text).is_empty());
    }
}
