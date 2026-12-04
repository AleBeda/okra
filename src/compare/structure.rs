//! Structure of a side, for the summary: its paragraph numbers (`[0012]`, `(0012)`,
//! `【0012】`) and its claims (okra's `[[claim N]]` markers; in other texts the numbered
//! lines after a claims heading, or without one, runs of numbered lines that mention a
//! claim), each checked as a sequence. Numbering runs 1…N by rule, so gaps, duplicates and
//! numbers out of order are errors without any reference. Claims restarting at 1 are another
//! set: a European B1 prints them in English, German and French.

use super::Side;

/// A numbered sequence as found, and what is wrong with it.
#[derive(Default, Debug, PartialEq)]
pub struct Sequence {
    pub count: usize,
    pub first: Option<u32>,
    pub last: Option<u32>,
    /// Numbers between the first and the last that never occur.
    pub missing: Vec<u32>,
    /// Numbers that occur more than once.
    pub duplicates: Vec<u32>,
    /// Places where a number is lower than the one before.
    pub out_of_order: usize,
}

#[derive(Default)]
pub struct Structure {
    pub paragraphs: Sequence,
    /// The claim sets, in order (empty when no claims were found).
    pub claims: Vec<Sequence>,
}

pub fn measure(side: &Side) -> Structure {
    let text: String = side
        .pages
        .iter()
        .map(|(_, t)| t.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    Structure {
        paragraphs: sequence(&paragraph_numbers(&text)),
        claims: {
            let n = if side.okra {
                okra_claims(&text)
            } else {
                claims_after_heading(&text).unwrap_or_else(|| claim_runs(&text))
            };
            sets(&n).iter().map(|s| sequence(s)).collect()
        },
    }
}

/// Paragraph numbers: four or five digits in brackets, parentheses or lenticular brackets at the
/// start of a line, where a paragraph begins (`(1990)` in a citation is no paragraph number).
pub fn paragraph_numbers(text: &str) -> Vec<u32> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim_start().trim_start_matches('`');
        let mut c = t.chars();
        let close = match c.next() {
            Some('[') => ']',
            Some('(') => ')',
            Some('【') => '】',
            _ => continue,
        };
        // Four or five digits (`[00395]` in newer EP publications); in parentheses only with
        // a leading zero: `(1302), the DPS displays` is a reference numeral at a line start,
        // `(0012)` a paragraph number.
        let digits: String = c.clone().take_while(|d| d.is_ascii_digit()).collect();
        if (4..=5).contains(&digits.len())
            && c.nth(digits.len()) == Some(close)
            && (close != ')' || digits.starts_with('0'))
        {
            out.push(digits.parse().unwrap());
        }
    }
    out
}

/// okra's claim markers `[[claim N]]` (and `[[claim N, …]]`).
pub fn okra_claims(text: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("[[claim ") {
        let tail = &rest[i + 8..];
        let n: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = n.parse() {
            out.push(n);
        }
        rest = tail;
    }
    out
}

/// Claims headings in the corpus' languages.
const HEADINGS: &[&str] = &[
    "what is claimed is",
    "what is claimed",
    "i claim",
    "we claim",
    "the invention claimed is",
    "claims",
    "patentansprüche",
    "patentanspriiche",
    "ansprüche",
    "revendications",
    "請求の範囲",
    "特許請求の範囲",
    "청구범위",
    "权利要求书",
    "權利要求",
];

/// Claim numbers in a text without markup: the first claims heading starts the section,
/// then each line starting with a number and `.` or `)` is a claim (`1. A device …`); a
/// set in another language under its own heading follows (numbering restarting at 1).
fn claims_after_heading(text: &str) -> Option<Vec<u32>> {
    let start = text
        .lines()
        .scan(0usize, |at, l| {
            let here = *at;
            *at += l.len() + 1;
            Some((here, l))
        })
        .filter(|(_, l)| {
            let lower = l.to_lowercase();
            let t = lower.trim().trim_end_matches([':', '.']);
            HEADINGS
                .iter()
                .any(|h| t == *h || (t.starts_with(h) && t.len() <= h.len() + 2))
        })
        .map(|(at, _)| at)
        .next()?;
    let mut out: Vec<u32> = Vec::new();
    for line in text[start.min(text.len())..].lines().skip(1) {
        let t = line.trim_start();
        let n: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        if n.is_empty() || n.len() > 3 {
            continue;
        }
        let after = t[n.len()..].trim_start();
        if !after.starts_with(['.', ')']) {
            continue;
        }
        // A claim continues the numbering (the next number, or one skipped: a lost claim)
        // or starts a set at 1; other numbered lines (a list in a claim, a table) are not.
        let k: u32 = n.parse().unwrap();
        if k == 1 || out.last().is_some_and(|&p| k > p && k <= p + 2) {
            out.push(k);
        }
    }
    Some(out)
}

/// Claim numbers split into sets where the numbering starts again at 1.
pub fn sets(n: &[u32]) -> Vec<Vec<u32>> {
    let mut out: Vec<Vec<u32>> = Vec::new();
    for &k in n {
        match out.last_mut() {
            Some(set) if !(k == 1 && !set.is_empty()) => set.push(k),
            _ => out.push(vec![k]),
        }
    }
    out
}

/// Words that show a numbered line is a claim (`as claimed in claim 1`, `nach Anspruch 1`,
/// `selon la revendication 1`).
const CLAIM_WORDS: &[&str] = &[
    "claim",
    "anspruch",
    "ansprüche",
    "revendication",
    "請求項",
    "청구항",
    "权利要求",
];

/// Claims in a text without a claims heading (old European B1s print them in columns
/// without one): runs of lines starting `1.`, `2.` … in order, kept when one of their lines
/// mentions a claim.
fn claim_runs(text: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let mut run: Vec<u32> = Vec::new();
    let mut mentions = false;
    let close = |run: &mut Vec<u32>, mentions: &mut bool, out: &mut Vec<u32>| {
        if run.len() >= 2 && *mentions {
            out.append(run);
        }
        run.clear();
        *mentions = false;
    };
    for line in text.lines() {
        let t = line.trim_start();
        let n: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        let numbered = !n.is_empty()
            && n.len() <= 3
            && t[n.len()..].trim_start().starts_with(['.', ')'])
            && t[n.len()..].trim_start()[1..].starts_with(' ');
        if numbered {
            let k: u32 = n.parse().unwrap();
            if k == 1 || run.last().is_none_or(|&p| k <= p || k > p + 2) {
                close(&mut run, &mut mentions, &mut out);
                if k != 1 {
                    continue;
                }
            }
            run.push(k);
        }
        let lower = line.to_lowercase();
        if !run.is_empty() && CLAIM_WORDS.iter().any(|w| lower.contains(w)) {
            mentions = true;
        }
    }
    close(&mut run, &mut mentions, &mut out);
    out
}

/// What a sequence of numbers says about itself.
pub fn sequence(n: &[u32]) -> Sequence {
    let mut s = Sequence {
        count: n.len(),
        first: n.iter().copied().min(),
        last: n.iter().copied().max(),
        ..Default::default()
    };
    s.out_of_order = n.windows(2).filter(|w| w[1] < w[0]).count();
    let mut sorted = n.to_vec();
    sorted.sort_unstable();
    for w in sorted.windows(2) {
        if w[0] == w[1] && s.duplicates.last() != Some(&w[0]) {
            s.duplicates.push(w[0]);
        }
    }
    if let (Some(a), Some(b)) = (s.first, s.last) {
        sorted.dedup();
        let mut it = sorted.iter().peekable();
        for k in a..=b {
            if it.peek() == Some(&&k) {
                it.next();
            } else if s.missing.len() < 1000 {
                s.missing.push(k);
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraph_numbers_in_three_bracket_styles() {
        assert_eq!(
            paragraph_numbers(
                "[0001] a\n(0002) b\n【0003】 c (1990)\n[123456]\n(001)\n`[0004]` d\n(1302), the DPS\n[00005] e"
            ),
            vec![1, 2, 3, 4, 5]
        );
    }

    #[test]
    fn sequences_report_gaps_duplicates_and_order() {
        let s = sequence(&[1, 2, 4, 4, 3, 6]);
        assert_eq!(s.missing, vec![5]);
        assert_eq!(s.duplicates, vec![4]);
        assert_eq!(s.out_of_order, 1);
        assert_eq!((s.first, s.last, s.count), (Some(1), Some(6), 6));
    }

    #[test]
    fn claims_follow_the_heading() {
        let t = "1. Introduction\nWhat is claimed is:\n1. A device.\n2. The device of claim 1.\n 3) A method.\n250. a numbered item\n";
        assert_eq!(claims_after_heading(t), Some(vec![1, 2, 3]));
        assert_eq!(claims_after_heading("no heading\n1. x"), None);
        let t = "1. Introduction text\nmore\n1. A device comprising a unit.\n2. A device as claimed in claim 1.\n1. Bauelement mit\n2. Bauelement nach Anspruch 1.\n3. Bauelement nach Anspruch 2.";
        assert_eq!(claim_runs(t), vec![1, 2, 1, 2, 3]);
        assert_eq!(
            sets(&[1, 2, 3, 1, 2, 1]),
            vec![vec![1, 2, 3], vec![1, 2], vec![1]]
        );
        assert_eq!(
            okra_claims("`[[claim 1]]` a `[[claim 2, 1]]` b"),
            vec![1, 2]
        );
    }
}
