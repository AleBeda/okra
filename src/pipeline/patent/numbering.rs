//! Paragraph and claim numbering as a sanity check (owner: double-check when paragraph or
//! claim numbers have gaps). Numbering runs 1…N by rule, so a number missing between its
//! neighbours, one occurring twice or one lower than the one before points at text okra lost
//! or misplaced. `damaged_label` recognises a paragraph number OCR misread inside a paragraph
//! (`.0177]` for `[0177]`), where the text pass then starts the paragraph again; `check`
//! reports what is still wrong in the finished text.

use crate::compare::structure::{Sequence, okra_claims, sequence, sets};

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
    if token.strip_prefix(['[', '【']) == Some(&format!("{k:0width$}")[..]) {
        return true;
    }
    let digits = format!("{k:0width$}");
    let Some(at) = token.find(&digits) else {
        return false;
    };
    let (before, after) = (&token[..at], &token[at + digits.len()..]);
    let marks = |s: &str| s.chars().count() <= 1 && s.chars().all(|c| "[(.|lI1]):".contains(c));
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
        assert_eq!(label("[0118][第4実施形態] 図"), Some((118, 4)));
        assert_eq!(bare_label("0096"), Some((96, 4)));
        assert_eq!(bare_label("[0102"), Some((102, 4)));
        assert_eq!(bare_label("[0102]"), None);
        assert_eq!(bare_label("2019"), None);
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
