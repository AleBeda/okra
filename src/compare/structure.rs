//! Structure of a side, for the summary: its paragraph numbers (`[0012]`, `(0012)`,
//! `【0012】`) and its claims (okra's `[[claim N]]` markers; in other texts the numbered
//! lines after a claims heading), each checked as a sequence. Numbering runs 1…N by rule, so
//! gaps, duplicates and numbers out of order are errors without any reference.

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
    /// `None` when no claims section was found.
    pub claims: Option<Sequence>,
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
        claims: if side.okra {
            let n = okra_claims(&text);
            (!n.is_empty()).then(|| sequence(&n))
        } else {
            claims_after_heading(&text).map(|n| sequence(&n))
        },
    }
}

/// Paragraph numbers: four digits in brackets, parentheses or lenticular brackets.
pub fn paragraph_numbers(text: &str) -> Vec<u32> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    for i in 0..c.len() {
        let close = match c[i] {
            '[' => ']',
            '(' => ')',
            '【' => '】',
            _ => continue,
        };
        let digits: String = c[i + 1..].iter().take(4).collect();
        if digits.len() == 4
            && digits.chars().all(|d| d.is_ascii_digit())
            && c.get(i + 5) == Some(&close)
        {
            out.push(digits.parse().unwrap());
        }
    }
    out
}

/// okra's claim markers `[[claim N]]` (and `[[claim N, …]]`).
fn okra_claims(text: &str) -> Vec<u32> {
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
    "ansprüche",
    "revendications",
    "請求の範囲",
    "特許請求の範囲",
    "청구범위",
    "权利要求书",
    "權利要求",
];

/// Claim numbers in a text without markup: the last claims heading starts the section, then
/// each line starting with a number and `.` or `)` is a claim (`1. A device …`).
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
        .last()?;
    let mut out = Vec::new();
    for line in text[start.min(text.len())..].lines().skip(1) {
        let t = line.trim_start();
        let n: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        if n.is_empty() || n.len() > 3 {
            continue;
        }
        let after = t[n.len()..].trim_start();
        if after.starts_with(['.', ')']) {
            out.push(n.parse().unwrap());
        }
    }
    Some(out)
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
            paragraph_numbers("[0001] a (0002) b 【0003】 c [12345] (001)"),
            vec![1, 2, 3]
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
        let t = "1. Introduction\nWhat is claimed is:\n1. A device.\n2. The device of claim 1.\n 3) A method.\n";
        assert_eq!(claims_after_heading(t), Some(vec![1, 2, 3]));
        assert_eq!(claims_after_heading("no heading\n1. x"), None);
        assert_eq!(
            okra_claims("`[[claim 1]]` a `[[claim 2, 1]]` b"),
            vec![1, 2]
        );
    }
}
