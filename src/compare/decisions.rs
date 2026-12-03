//! Decisions saved from the review page, read back into the summary (`--decisions FILE`):
//! how often each side was right where the two differ, each side's share of errors with a
//! 95 % Wilson interval, and its estimated number of errors among all differences. The
//! estimate is made per kind of difference and summed (the sample may hold a kind more or
//! less often than the comparison does); after an exhaustive review the counts are exact.

use super::Comparison;
use super::align::Kind;
use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Deserialize)]
struct File {
    fingerprint: Option<String>,
    decisions: Vec<Decision>,
}

#[derive(Deserialize)]
struct Decision {
    difference: usize,
    kind: Option<String>,
    verdict: String,
}

/// Verdict counts: first right, second right, both wrong, can't tell.
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Counts {
    pub first: usize,
    pub second: usize,
    pub both: usize,
    pub unsure: usize,
}

impl Counts {
    /// Decided (can't tell left out).
    pub fn decided(&self) -> usize {
        self.first + self.second + self.both
    }
    pub fn first_wrong(&self) -> usize {
        self.second + self.both
    }
    pub fn second_wrong(&self) -> usize {
        self.first + self.both
    }
}

/// A side's errors among the differences.
#[derive(Debug, PartialEq)]
pub struct Estimate {
    /// Share of the decided differences where it is wrong, with a 95 % interval.
    pub share: (f64, f64, f64),
    /// Estimated errors among all differences, with the interval scaled alike.
    pub errors: (f64, f64, f64),
}

pub struct Review {
    /// The decisions were saved for this very comparison.
    pub same_comparison: bool,
    pub counts: Counts,
    pub by_kind: Vec<(Kind, Counts, usize)>,
    pub first: Estimate,
    pub second: Estimate,
    /// Every difference decided: the counts are exact, not estimates.
    pub exhaustive: bool,
}

pub fn load(path: &std::path::Path, c: &Comparison) -> Result<Review> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let file: File = serde_json::from_str(&text)
        .with_context(|| format!("{} is not a decisions file", path.display()))?;
    let same = file.fingerprint.as_deref() == Some(super::review::fingerprint(c).as_str());
    let diffs = &c.alignment.differences;
    let mut counts = Counts::default();
    let mut per: Vec<Counts> = vec![Counts::default(); Kind::ALL.len()];
    let mut seen = std::collections::HashSet::new();
    for d in &file.decisions {
        if !seen.insert(d.difference) {
            continue;
        }
        // The kind from this comparison when it is the same one, else as saved.
        let kind = if same {
            diffs.get(d.difference.wrapping_sub(1)).map(|x| x.kind)
        } else {
            d.kind
                .as_deref()
                .and_then(|k| Kind::ALL.iter().copied().find(|x| x.name() == k))
        };
        let slot = |c: &mut Counts| match d.verdict.as_str() {
            "first" => c.first += 1,
            "second" => c.second += 1,
            "both_wrong" => c.both += 1,
            _ => c.unsure += 1,
        };
        slot(&mut counts);
        if let Some(k) = kind {
            slot(&mut per[Kind::ALL.iter().position(|x| *x == k).unwrap()]);
        }
    }
    let totals: Vec<usize> = Kind::ALL
        .iter()
        .map(|k| diffs.iter().filter(|d| d.kind == *k).count())
        .collect();
    let by_kind: Vec<(Kind, Counts, usize)> = Kind::ALL
        .iter()
        .enumerate()
        .map(|(i, k)| (*k, per[i], totals[i]))
        .collect();
    let exhaustive = same && counts.decided() + counts.unsure >= diffs.len() && !diffs.is_empty();
    Ok(Review {
        same_comparison: same,
        first: estimate(&by_kind, counts, Counts::first_wrong, diffs.len()),
        second: estimate(&by_kind, counts, Counts::second_wrong, diffs.len()),
        counts,
        by_kind,
        exhaustive,
    })
}

/// A side's errors: the pooled share with its Wilson interval, and the errors summed over
/// the kinds (each kind's share times its number of differences; a kind without decisions
/// takes the pooled share).
fn estimate(
    by_kind: &[(Kind, Counts, usize)],
    pooled: Counts,
    wrong: fn(&Counts) -> usize,
    total: usize,
) -> Estimate {
    let (p, lo, hi) = wilson(wrong(&pooled), pooled.decided());
    let errors: f64 = by_kind
        .iter()
        .map(|(_, c, n)| {
            let share = if c.decided() > 0 {
                wrong(c) as f64 / c.decided() as f64
            } else {
                p
            };
            share * *n as f64
        })
        .sum();
    let scale = if p > 0.0 { errors / p } else { total as f64 };
    Estimate {
        share: (p, lo, hi),
        errors: (errors, lo * scale, hi * scale),
    }
}

/// Share k/n with its 95 % Wilson interval.
pub fn wilson(k: usize, n: usize) -> (f64, f64, f64) {
    if n == 0 {
        return (0.0, 0.0, 0.0);
    }
    let (k, n, z) = (k as f64, n as f64, 1.96_f64);
    let p = k / n;
    let d = 1.0 + z * z / n;
    let centre = (p + z * z / (2.0 * n)) / d;
    let half = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / d;
    (p, (centre - half).max(0.0), (centre + half).min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wilson_interval_is_sane() {
        let (p, lo, hi) = wilson(5, 10);
        assert!((p - 0.5).abs() < 1e-9);
        assert!(lo > 0.2 && lo < 0.25 && hi > 0.75 && hi < 0.8);
        assert_eq!(wilson(0, 0), (0.0, 0.0, 0.0));
    }

    #[test]
    fn errors_are_summed_per_kind() {
        // Characters: 10 decided, first wrong in 2, 100 differences of that kind; words: 10
        // decided, first wrong in 8, 20 differences: 2/10·100 + 8/10·20 = 36 errors.
        let c = |first, second| Counts {
            first,
            second,
            both: 0,
            unsure: 0,
        };
        let by_kind = vec![(Kind::Character, c(8, 2), 100), (Kind::Word, c(2, 8), 20)];
        let e = estimate(&by_kind, c(10, 10), Counts::first_wrong, 120);
        assert!((e.errors.0 - 36.0).abs() < 1e-9);
        assert!((e.share.0 - 0.5).abs() < 1e-9);
    }
}
