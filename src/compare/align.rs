//! Word alignment of two cleaned sides. Words are compared by a folded key (quotes, dashes,
//! full-width forms, ligatures and sub-/superscript digits folded; punctuation at a word's
//! ends dropped), so notation alone is no difference; it is counted apart. Case is kept: a
//! `leSS` or `Space` in mid-sentence is an OCR error. The diff
//! is anchored (patience: words unique to both sides first, then the gaps between them), so
//! a missing paragraph or a garbled line stays a local difference instead of shifting the
//! rest. Each difference is classified: a character slip, a word split or joined, other
//! words, text only on one side, a longer differing passage, or text moved elsewhere.

use super::clean::Cleaned;
use similar::{Algorithm, DiffOp, capture_diff_slices};
use std::collections::HashSet;
use std::ops::Range;

/// A word as written, its comparison key and its page.
#[derive(Clone, Debug)]
pub struct Token {
    pub text: String,
    pub key: String,
    pub page: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Same number of words, each one or two characters apart (`tbe` / `the`).
    Character,
    /// The same letters split into words differently (`illustrated` / `illus trated`,
    /// `prior-art` / `prior art`, `cannot` / `can not`).
    Split,
    /// A few words differ (`devise comprising` / `device comprises`).
    Word,
    /// Text only on the first side.
    OnlyFirst,
    /// Text only on the second side.
    OnlySecond,
    /// A longer passage that differs throughout (a table, a formula, a garbled block).
    Passage,
    /// The same text at another place on the other side (reading order).
    Moved,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Character,
        Kind::Split,
        Kind::Word,
        Kind::OnlyFirst,
        Kind::OnlySecond,
        Kind::Passage,
        Kind::Moved,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Kind::Character => "character",
            Kind::Split => "split or joined",
            Kind::Word => "word",
            Kind::OnlyFirst => "only in first",
            Kind::OnlySecond => "only in second",
            Kind::Passage => "passage",
            Kind::Moved => "moved",
        }
    }
}

/// One difference: its kind and the words it covers on each side.
#[derive(Clone, Debug)]
pub struct Difference {
    pub kind: Kind,
    pub a: Range<usize>,
    pub b: Range<usize>,
}

pub struct Alignment {
    pub tokens: [Vec<Token>; 2],
    /// Words aligned as equal.
    pub equal: usize,
    /// Equal words written differently (`R¹`/`R1`, quotes, punctuation at the ends).
    pub notation: usize,
    pub differences: Vec<Difference>,
}

impl Alignment {
    /// Share of words in agreement: 2·equal / (words on both sides).
    pub fn agreement(&self) -> f64 {
        let n = self.tokens[0].len() + self.tokens[1].len();
        if n == 0 {
            1.0
        } else {
            2.0 * self.equal as f64 / n as f64
        }
    }
}

/// Longest replacement still classed as a few words; longer ones are passages.
const FEW: usize = 6;
/// Shortest run that may count as moved.
const MOVED_MIN: usize = 8;

pub fn align(a: &Cleaned, b: &Cleaned) -> Alignment {
    let ta = tokens(a);
    let tb = tokens(b);
    let ka: Vec<&str> = ta.iter().map(|t| t.key.as_str()).collect();
    let kb: Vec<&str> = tb.iter().map(|t| t.key.as_str()).collect();
    let ops = capture_diff_slices(Algorithm::Patience, &ka, &kb);
    let (mut equal, mut notation) = (0, 0);
    let mut differences = Vec::new();
    for op in ops {
        match op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                equal += len;
                notation += (0..len)
                    .filter(|&k| bare(&ta[old_index + k].text) != bare(&tb[new_index + k].text))
                    .count();
            }
            DiffOp::Delete {
                old_index,
                old_len,
                new_index,
            } => differences.push(Difference {
                kind: Kind::OnlyFirst,
                a: old_index..old_index + old_len,
                b: new_index..new_index,
            }),
            DiffOp::Insert {
                old_index,
                new_index,
                new_len,
            } => differences.push(Difference {
                kind: Kind::OnlySecond,
                a: old_index..old_index,
                b: new_index..new_index + new_len,
            }),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                let a = old_index..old_index + old_len;
                let b = new_index..new_index + new_len;
                let joined = |t: &[Token]| -> String {
                    t.iter()
                        .flat_map(|x| x.key.chars())
                        .filter(|&c| c != '-')
                        .collect()
                };
                let kind = if joined(&ta[a.clone()]) == joined(&tb[b.clone()]) {
                    Kind::Split
                } else if old_len == new_len
                    && a.clone()
                        .zip(b.clone())
                        .all(|(i, j)| close(&ta[i].key, &tb[j].key))
                {
                    Kind::Character
                } else if old_len <= FEW && new_len <= FEW {
                    Kind::Word
                } else {
                    Kind::Passage
                };
                differences.push(Difference { kind, a, b });
            }
        }
    }
    mark_moved(&mut differences, &ta, &tb);
    Alignment {
        tokens: [ta, tb],
        equal,
        notation,
        differences,
    }
}

/// A side's words, page by page.
pub fn tokens(side: &Cleaned) -> Vec<Token> {
    let mut out = Vec::new();
    for (page, (_, text)) in side.pages.iter().enumerate() {
        for w in text.split_whitespace() {
            // Paragraph numbers are measured as structure, not compared as words (an office
            // XML numbers paragraphs an old print doesn't).
            if is_paragraph_number(w) {
                continue;
            }
            for piece in split_cjk(w) {
                let key = key(&piece);
                if !key.is_empty() {
                    out.push(Token {
                        text: piece,
                        key,
                        page,
                    });
                }
            }
        }
    }
    out
}

/// `[0012]`, `(0012)`, `【0012】`, and five digits (`[00395]`, newer EP publications).
pub(super) fn is_paragraph_number(w: &str) -> bool {
    let w = w.trim_end_matches([',', '.', ':']);
    let inner = w
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .or_else(|| w.strip_prefix('(').and_then(|x| x.strip_suffix(')')))
        .or_else(|| w.strip_prefix('【').and_then(|x| x.strip_suffix('】')));
    inner.is_some_and(|x| (4..=5).contains(&x.len()) && x.chars().all(|c| c.is_ascii_digit()))
}

/// CJK text has no spaces: each CJK character is a word of its own.
fn split_cjk(w: &str) -> Vec<String> {
    if !w.chars().any(is_cjk) {
        return vec![w.to_string()];
    }
    let mut out = Vec::new();
    let mut run = String::new();
    for c in w.chars() {
        if is_cjk(c) {
            if !run.is_empty() {
                out.push(std::mem::take(&mut run));
            }
            out.push(c.to_string());
        } else {
            run.push(c);
        }
    }
    if !run.is_empty() {
        out.push(run);
    }
    out
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff)
}

/// The comparison key: folded notation, no punctuation at the ends.
pub fn key(w: &str) -> String {
    let folded = crate::eval::fold_width(&crate::eval::fold_quotes(w));
    let mut s = String::new();
    for c in folded.chars() {
        match c {
            'ﬁ' => s.push_str("fi"),
            'ﬂ' => s.push_str("fl"),
            'ﬀ' => s.push_str("ff"),
            '–' | '—' | '‐' | '‑' | '−' => s.push('-'),
            '₀'..='₉' => s.push(char::from(b'0' + (c as u32 - '₀' as u32) as u8)),
            '⁰' | '⁴'..='⁹' => s.push(char::from(b'0' + (c as u32 - '⁰' as u32) as u8)),
            '¹' => s.push('1'),
            '²' => s.push('2'),
            '³' => s.push('3'),
            _ => s.push(c),
        }
    }
    s.trim_matches(|c: char| !c.is_alphanumeric()).to_string()
}

/// A word with the punctuation at its ends dropped, as written (for the notation count).
fn bare(w: &str) -> &str {
    w.trim_matches(|c: char| !c.is_alphanumeric())
}

/// Two keys one or two characters apart (and not two short different words).
fn close(a: &str, b: &str) -> bool {
    let d = crate::eval::levenshtein(a, b);
    d <= 2 && d < a.chars().count().max(b.chars().count())
}

/// Runs only on one side that match a run only on the other side (most of their words in
/// common): the same text at another place, not missing and extra.
fn mark_moved(diffs: &mut [Difference], ta: &[Token], tb: &[Token]) {
    let one_sided = |d: &Difference| matches!(d.kind, Kind::OnlyFirst | Kind::Passage);
    let other_sided = |d: &Difference| matches!(d.kind, Kind::OnlySecond | Kind::Passage);
    let set = |toks: &[Token], r: &Range<usize>| -> HashSet<String> {
        toks[r.clone()].iter().map(|t| t.key.clone()).collect()
    };
    let n = diffs.len();
    let mut used = vec![false; n];
    for i in 0..n {
        if used[i] || !one_sided(&diffs[i]) || diffs[i].a.len() < MOVED_MIN {
            continue;
        }
        let sa = set(ta, &diffs[i].a);
        for j in 0..n {
            if j == i || used[j] || !other_sided(&diffs[j]) || diffs[j].b.len() < MOVED_MIN {
                continue;
            }
            let sb = set(tb, &diffs[j].b);
            let common = sa.intersection(&sb).count();
            if common * 10 >= sa.len().max(sb.len()) * 8 {
                used[i] = true;
                used[j] = true;
                diffs[i].kind = Kind::Moved;
                diffs[j].kind = Kind::Moved;
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cleaned(t: &str) -> Cleaned {
        Cleaned {
            pages: vec![("p. 1".into(), t.into())],
            ..Default::default()
        }
    }

    #[test]
    fn keys_fold_notation() {
        assert_eq!(key("R¹,"), "R1");
        assert_eq!(key("“Device”"), "Device");
        assert_eq!(key("C₁-C₆"), "C1-C6");
        assert_eq!(key("eﬃcient"), key("eﬃcient"));
        assert_eq!(key("—"), "");
    }

    #[test]
    fn differences_are_classified_and_stay_local() {
        let a = cleaned("The device comprises a sensing unit which detects taps on the panel.");
        let b = cleaned("Tbe device comprises a unit which detects many taps on the pane1.");
        let al = align(&a, &b);
        let kinds: Vec<Kind> = al.differences.iter().map(|d| d.kind).collect();
        assert_eq!(
            kinds,
            [
                Kind::Character,
                Kind::OnlyFirst,
                Kind::OnlySecond,
                Kind::Character
            ]
        );
        assert_eq!(al.equal, 9);
    }

    #[test]
    fn notation_is_counted_apart() {
        let al = align(&cleaned("R¹ is “alkyl”."), &cleaned("R1 is \"alkyl\""));
        assert!(al.differences.is_empty());
        assert_eq!(al.notation, 1);
    }

    #[test]
    fn split_words_are_their_own_kind() {
        let al = align(
            &cleaned("which are illustrated in the prior-art figures"),
            &cleaned("which are illus trated in the prior art figures"),
        );
        let kinds: Vec<Kind> = al.differences.iter().map(|d| d.kind).collect();
        assert_eq!(kinds, [Kind::Split, Kind::Split]);
    }

    #[test]
    fn a_paragraph_elsewhere_is_moved() {
        let p = "one two three four five six seven eight nine ten";
        let q = "eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen";
        let a = cleaned(&format!("alpha beta gamma delta {p} {q}"));
        let b = cleaned(&format!("alpha beta gamma delta {q} {p}"));
        let al = align(&a, &b);
        assert!(al.differences.iter().all(|d| d.kind == Kind::Moved));
        assert_eq!(al.differences.len(), 2);
    }
}
