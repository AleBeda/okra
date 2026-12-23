//! An office communication's numbered sections (PLAN 25, ADR-0201): an EPO search opinion or
//! examination report numbers its points `1`, `1.1`, `2`, `2.1.3` …, under headings with their
//! legal basis (`Novelty`, `3 Art. 54(1) and (2) EPC`). Read from a scan, two slips remain:
//! a heading runs into its section and the next one (`Novelty 3 Art. 54(1) and (2) EPC 3.1 D1
//! discloses …`: `run_in` gives where to split), and a section number loses its dot (`41` for
//! `4.1`, `45.3` for `4.5.3`: `renumber` reads it again from its neighbours). Pure.

/// Longest heading, in words (`Sufficiency of disclosure`, `Form and Content`).
const HEADING_WORDS: usize = 4;

/// Words that start a section's legal basis.
const BASIS: &[&str] = &["art.", "arts.", "article", "articles", "rule", "rules"];

/// A section number as printed: `3`, `3.1`, `4.5.3`, `2.` (parts of one or two digits).
pub fn number(token: &str) -> Option<Vec<u32>> {
    let t = token.strip_suffix('.').unwrap_or(token);
    let parts: Vec<&str> = t.split('.').collect();
    let ok = !t.is_empty()
        && parts.len() <= 5
        && parts.iter().all(|p| {
            (1..=2).contains(&p.len())
                && p.chars().all(|c| c.is_ascii_digit())
                && !p.starts_with('0')
        });
    ok.then(|| parts.iter().map(|p| p.parse().unwrap_or(0)).collect())
}

/// Digits and dots only, as OCR may have left them (`41`, `45.3`).
pub fn numeric(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 9
        && token.chars().all(|c| c.is_ascii_digit() || c == '.')
        && token.starts_with(|c: char| c.is_ascii_digit())
}

/// Whether `next` can follow `prev`: its first subsection (`4` → `4.1`), or the next number
/// at its level or a level above (`4.5.2` → `4.5.3`, `4.6`, `5`).
pub fn follows(prev: &[u32], next: &[u32]) -> bool {
    if next.len() == prev.len() + 1 && next[..prev.len()] == *prev && next[prev.len()] == 1 {
        return true;
    }
    (1..=prev.len()).any(|k| {
        next.len() == k && next[..k - 1] == prev[..k - 1] && next[k - 1] == prev[k - 1] + 1
    })
}

/// The readings of `digits` with dots put back (`453` → `4.5.3`, `45.3`, `4.53`, `453`).
fn readings(digits: &str) -> Vec<Vec<u32>> {
    let mut out = Vec::new();
    // Each gap between two digits: a dot or not.
    let gaps = digits.len().saturating_sub(1);
    for mask in 0u32..(1 << gaps) {
        let mut t = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && mask & (1 << (i - 1)) != 0 {
                t.push('.');
            }
            t.push(c);
        }
        if let Some(n) = number(&t) {
            out.push(n);
        }
    }
    out
}

/// The section number a paragraph's first word should be, if OCR lost a dot in it: the one
/// reading of its digits that follows `prev` and that `next` follows, where the word as read
/// does not follow `prev`. `41` between `4` and `4.2` is `4.1`; `45.3` between `4.5.2` and
/// `4.6` is `4.5.3`.
pub fn renumber(prev: &[u32], token: &str, next: &[u32]) -> Option<String> {
    if !numeric(token) || number(token).is_some_and(|n| follows(prev, &n)) {
        return None;
    }
    let digits: String = token.chars().filter(char::is_ascii_digit).collect();
    let fits: Vec<Vec<u32>> = readings(&digits)
        .into_iter()
        .filter(|r| follows(prev, r) && follows(r, next))
        .collect();
    match fits.as_slice() {
        [one] => Some(one.iter().map(u32::to_string).collect::<Vec<_>>().join(".")),
        _ => None,
    }
}

/// The section number a paragraph starts with, as read (its first word), if it is one.
pub fn leading(text: &str) -> Option<(&str, Vec<u32>)> {
    let first = text.split_whitespace().next()?;
    number(first).map(|n| (first, n))
}

/// Where a paragraph that starts with a heading run into its section should be split (byte
/// offsets into `text`, after `skip` bytes of leading markers): before the section number
/// (`Novelty | 3 Art. 54(1) and (2) EPC`) and, when the next section runs on after the legal
/// basis, before its number (`… EPC | 3.1 D1 discloses`, also misread: `… EPC | 41 D1 is`).
/// Empty when the paragraph is no such heading.
pub fn run_in(text: &str, skip: usize) -> Vec<usize> {
    // A heading (one to four words, the first capitalised, letters and hyphens only), a
    // one-level section number, the legal basis: the three together make the pattern.
    let all = word_offsets(text, skip);
    let Some(h) = all
        .iter()
        .take(HEADING_WORDS + 1)
        .position(|(_, w)| number(w).is_some())
        .filter(|&h| h >= 1)
    else {
        return Vec::new();
    };
    let heading = &all[..h];
    if !heading[0].1.starts_with(|c: char| c.is_uppercase())
        || !heading
            .iter()
            .all(|(_, w)| w.chars().all(|c| c.is_alphabetic() || c == '-'))
    {
        return Vec::new();
    }
    let words = &all[h..];
    let (Some(&(at, num)), Some(&(_, basis))) = (words.first(), words.get(1)) else {
        return Vec::new();
    };
    let Some(section) = number(num).filter(|n| n.len() == 1) else {
        return Vec::new();
    };
    if !BASIS.contains(&basis.to_lowercase().as_str()) {
        return Vec::new();
    }
    // The basis ends at `EPC` or `PCT` within a few words. After it, the paragraph ends, or
    // the next section starts (a number that starts with the section's, then its text);
    // anything else makes it a sentence that cites an article, not a heading.
    let Some(end) = words
        .iter()
        .take(12)
        .position(|(_, w)| matches!(w.trim_end_matches([',', ';', ':']), "EPC" | "PCT"))
    else {
        return Vec::new();
    };
    match (words.get(end + 1), words.get(end + 2)) {
        (None, _) => vec![at],
        (Some(&(next_at, next)), Some(_))
            if numeric(next)
                && next.starts_with(&section[0].to_string())
                && next.len() > section[0].to_string().len() =>
        {
            vec![at, next_at]
        }
        _ => Vec::new(),
    }
}

/// The words of `text` from byte `from`, with their byte offsets.
fn word_offsets(text: &str, from: usize) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text[from..].char_indices() {
        let i = from + i;
        if c.is_whitespace() {
            if let Some(s) = start.take() {
                out.push((s, &text[s..i]));
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        out.push((s, &text[s..]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut from = 0;
        for c in run_in(text, 0) {
            out.push(text[from..c].trim().to_string());
            from = c;
        }
        out.push(text[from..].trim().to_string());
        out
    }

    #[test]
    fn a_heading_run_into_its_sections_is_split() {
        assert_eq!(
            split("Novelty 3 Art. 54(1) and (2) EPC 3.1 D1 discloses the method of claim 1:"),
            [
                "Novelty",
                "3 Art. 54(1) and (2) EPC",
                "3.1 D1 discloses the method of claim 1:"
            ]
        );
        assert_eq!(
            split("Inventive Step 4 Art. 56 EPC 41 D1 is the closest prior art."),
            [
                "Inventive Step",
                "4 Art. 56 EPC",
                "41 D1 is the closest prior art."
            ]
        );
        assert_eq!(
            split("Amendments 1 Article 123(2) EPC"),
            ["Amendments", "1 Article 123(2) EPC"]
        );
        // Not a heading: ordinary sentences that start with a heading word.
        assert_eq!(split("Novelty is assessed below.").len(), 1);
        assert_eq!(
            split("Form and Content 5 Rule 42(1)(b) EPC"),
            ["Form and Content", "5 Rule 42(1)(b) EPC"]
        );
        // Sentences that cite an article: no heading.
        assert_eq!(split("See 3 Art. 54 EPC above.").len(), 1);
        assert_eq!(split("The objection under 3 Art. 54 EPC stands.").len(), 1);
        assert_eq!(split("Clarity 2 of the claims is lacking.").len(), 1);
        // A number after the basis that is not the next section: left as it is.
        assert_eq!(
            split("Clarity 2 Art. 84 EPC 15 claims are unclear.").len(),
            1
        );
    }

    #[test]
    fn a_lost_dot_is_put_back_from_the_neighbours() {
        assert_eq!(renumber(&[4], "41", &[4, 2]).as_deref(), Some("4.1"));
        assert_eq!(
            renumber(&[4, 5, 2], "45.3", &[4, 6]).as_deref(),
            Some("4.5.3")
        );
        // Read right: left alone.
        assert_eq!(renumber(&[4], "4.1", &[4, 2]), None);
        assert_eq!(renumber(&[10], "11", &[12]), None);
        // The next number does not confirm it: left alone (a paragraph starting `11 …`).
        assert_eq!(renumber(&[1], "11", &[3]), None);
        assert_eq!(renumber(&[4], "2024", &[4, 2]), None);
    }

    #[test]
    fn what_follows_what() {
        assert!(follows(&[4], &[4, 1]) && follows(&[4], &[5]));
        assert!(follows(&[4, 5, 2], &[4, 5, 3]) && follows(&[4, 5, 2], &[4, 6]));
        assert!(follows(&[4, 5, 2], &[5]) && !follows(&[4], &[4, 2]) && !follows(&[4], &[41]));
    }
}
