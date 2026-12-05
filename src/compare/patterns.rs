//! Discrepancy patterns for the review page (owner: review only a few samples of each type
//! of discrepancy, `said`/`Said`): a pattern is the kind of difference with the exact
//! differing words on both sides, so every `said` → `Said` is one, and each misread chemical
//! name stays its own. The review shows at most a few samples per pattern; each sample then
//! stands for its whole pattern (its weight), and the estimates are weighted.

use super::align::{Alignment, Difference};
use std::collections::HashMap;

/// Samples shown per pattern by default.
pub const PER_PATTERN: usize = 3;

/// The pattern of `d`: the differing words with the punctuation around them left out
/// (`space.` is `space`), `∅` for none; a single word differing only in case is named by the
/// letter that changes, `case: s → S` (every `said` → `Said`, `step` → `Step` of a text
/// layer that capitalises an initial s is one discrepancy).
pub fn pattern(al: &Alignment, d: &Difference) -> String {
    let bare = |t: &str| t.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let words = |side: usize, r: &std::ops::Range<usize>| -> Vec<String> {
        al.tokens[side][r.clone()]
            .iter()
            .map(|t| bare(&t.text))
            .filter(|w| !w.is_empty())
            .collect()
    };
    let (a, b) = (words(0, &d.a), words(1, &d.b));
    // Words differing only in case, pair by pair: named by the letters that change.
    if !a.is_empty() && a.len() == b.len() && a != b {
        let mut changes: Vec<String> = Vec::new();
        let case_only = a.iter().zip(&b).all(|(x, y)| {
            if x == y {
                return true;
            }
            if x.to_lowercase() != y.to_lowercase() {
                return false;
            }
            for (p, q) in x.chars().zip(y.chars()).filter(|(p, q)| p != q) {
                let c = format!("{p} → {q}");
                if !changes.contains(&c) {
                    changes.push(c);
                }
            }
            true
        });
        if case_only && !changes.is_empty() {
            return format!("case: {}", changes.join(", "));
        }
    }
    let show = |w: &[String]| {
        if w.is_empty() {
            "∅".to_string()
        } else {
            w.join(" ")
        }
    };
    format!("{}: {} → {}", d.kind.name(), show(&a), show(&b))
}

/// How many differences each pattern has.
pub fn sizes(al: &Alignment) -> HashMap<String, usize> {
    let mut out: HashMap<String, usize> = HashMap::new();
    for d in &al.differences {
        *out.entry(pattern(al, d)).or_default() += 1;
    }
    out
}

/// A difference on the review page: its index, its pattern, the pattern's size, and its
/// weight (the pattern's size over the samples shown of it).
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub index: usize,
    pub pattern: String,
    pub size: usize,
    pub weight: f64,
}

/// The differences to review: in `order` (a permutation of the indices), at most `per` of
/// each pattern (`None`: all), up to `limit` in all (`None`: no limit); each weighted by its
/// pattern's size over the samples taken of it.
pub fn sample(
    al: &Alignment,
    order: &[usize],
    per: Option<usize>,
    limit: Option<usize>,
) -> Vec<Pick> {
    let sizes = sizes(al);
    let mut taken: HashMap<String, usize> = HashMap::new();
    let mut picks: Vec<(usize, String)> = Vec::new();
    for &i in order {
        if limit.is_some_and(|l| picks.len() >= l) {
            break;
        }
        let p = pattern(al, &al.differences[i]);
        let n = taken.entry(p.clone()).or_default();
        if per.is_some_and(|m| *n >= m) {
            continue;
        }
        *n += 1;
        picks.push((i, p));
    }
    picks
        .into_iter()
        .map(|(index, pattern)| {
            let size = sizes[&pattern];
            let weight = size as f64 / taken[&pattern] as f64;
            Pick {
                index,
                pattern,
                size,
                weight,
            }
        })
        .collect()
}

/// The effective number of samples behind weighted counts (Kish): what a Wilson interval
/// is computed with, so ten samples standing for 400 differences count as ten, not 400.
pub fn effective_n(weights: &[f64]) -> f64 {
    let sum: f64 = weights.iter().sum();
    let squares: f64 = weights.iter().map(|w| w * w).sum();
    if squares > 0.0 {
        sum * sum / squares
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compare::align::{Kind, Token};

    fn alignment(pairs: &[(&str, &str)]) -> Alignment {
        let mut a = Vec::new();
        let mut b = Vec::new();
        let mut differences = Vec::new();
        for (x, y) in pairs {
            let tok = |t: &str| Token {
                text: t.to_string(),
                key: t.to_lowercase(),
                page: 0,
            };
            a.push(tok(x));
            b.push(tok(y));
            differences.push(Difference {
                kind: Kind::Character,
                a: a.len() - 1..a.len(),
                b: b.len() - 1..b.len(),
            });
        }
        Alignment {
            tokens: [a, b],
            equal: 0,
            notation: 0,
            differences,
        }
    }

    #[test]
    fn a_few_samples_per_pattern_each_standing_for_its_pattern() {
        let al = alignment(&[
            ("said", "Said"),
            ("step.", "Step."),
            ("tbe", "the"),
            ("said", "Said"),
            ("said stored", "Said Stored"),
            ("said", "Said"),
        ]);
        let order: Vec<usize> = (0..6).collect();
        let picks = sample(&al, &order, Some(3), None);
        let got: Vec<(usize, usize, f64)> =
            picks.iter().map(|p| (p.index, p.size, p.weight)).collect();
        assert_eq!(
            got,
            [
                (0, 5, 5.0 / 3.0),
                (1, 5, 5.0 / 3.0),
                (2, 1, 1.0),
                (3, 5, 5.0 / 3.0)
            ]
        );
        assert_eq!(picks[0].pattern, "case: s → S");
        assert_eq!(picks[2].pattern, "character: tbe → the");
        // All, and a limit.
        assert_eq!(sample(&al, &order, None, None).len(), 6);
        assert_eq!(sample(&al, &order, Some(3), Some(2)).len(), 2);
    }

    #[test]
    fn effective_samples() {
        assert_eq!(effective_n(&[1.0, 1.0, 1.0]), 3.0);
        assert!((effective_n(&[10.0, 10.0, 1.0]) - 441.0 / 201.0).abs() < 1e-9);
    }
}
