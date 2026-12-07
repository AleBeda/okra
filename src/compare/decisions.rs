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
    /// Before, differing words, after (saved since 2026-12-04): find the spot again in a
    /// later comparison.
    first_reading: Option<[String; 3]>,
    second_reading: Option<[String; 3]>,
}

/// Decided spots found again in another comparison (a later okra version): what the first
/// text reads there now.
#[derive(Default, Debug, PartialEq)]
pub struct Recheck {
    /// Judged wrong then, reads the right text now.
    pub fixed: usize,
    /// Judged wrong then, still reads the same.
    pub still_wrong: usize,
    /// Judged right then, still reads the same.
    pub kept: usize,
    /// Judged right then, reads something else now.
    pub broken: usize,
    /// Found, but reads neither of the two readings now.
    pub changed: usize,
    /// The context is gone (or the spot was a long passage, saved shortened).
    pub not_found: usize,
}

/// Verdict counts: first right, second right, both wrong, can't tell, snippet not useful
/// (missing, or not showing the place: left out of the estimates like can't tell).
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Counts {
    pub first: usize,
    pub second: usize,
    pub both: usize,
    pub unsure: usize,
    pub bad_snippet: usize,
    /// Owner (2026-12-07): the preferred side imperfect (`first_better`, counted in
    /// `first`), and both acceptable but imperfect (decided, neither wrong).
    pub first_imperfect: usize,
    pub second_imperfect: usize,
    pub both_imperfect: usize,
}

impl Counts {
    /// Decided (can't tell left out).
    pub fn decided(&self) -> usize {
        self.first + self.second + self.both + self.both_imperfect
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
    /// For this very comparison: (difference index, verdict).
    pub verdicts: Vec<(usize, String)>,
    /// For another comparison: the decided spots found again.
    pub recheck: Option<Recheck>,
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
            "bad_snippet" => c.bad_snippet += 1,
            "first_better" => {
                c.first += 1;
                c.first_imperfect += 1
            }
            "second_better" => {
                c.second += 1;
                c.second_imperfect += 1
            }
            "both_imperfect" => c.both_imperfect += 1,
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
    let exhaustive = same
        && counts.decided() + counts.unsure + counts.bad_snippet >= diffs.len()
        && !diffs.is_empty();
    let verdicts = if same {
        file.decisions
            .iter()
            .map(|d| (d.difference.wrapping_sub(1), d.verdict.clone()))
            .collect()
    } else {
        Vec::new()
    };
    let recheck = (!same).then(|| recheck(&file.decisions, &c.alignment.tokens[0]));
    // For this very comparison, by discrepancy pattern (the review shows a few samples of
    // each: they stand for the whole pattern); else by kind.
    let (first, second) = if same {
        (
            by_pattern(c, &verdicts, &by_kind, counts, Counts::first_wrong),
            by_pattern(c, &verdicts, &by_kind, counts, Counts::second_wrong),
        )
    } else {
        (
            estimate(&by_kind, counts, Counts::first_wrong, diffs.len()),
            estimate(&by_kind, counts, Counts::second_wrong, diffs.len()),
        )
    };
    Ok(Review {
        same_comparison: same,
        verdicts,
        recheck,
        first,
        second,
        counts,
        by_kind,
        exhaustive,
    })
}

/// Keys of a reading's words, as the alignment compares them (paragraph numbers left out).
fn keys(s: &str) -> Vec<String> {
    s.split_whitespace()
        .filter(|w| !super::align::is_paragraph_number(w))
        .map(super::align::key)
        .filter(|k| !k.is_empty())
        .collect()
}

/// Finds each decided spot in the first text of a new comparison by its context (up to three
/// words before and after) and tells what it reads there now.
fn recheck(decisions: &[Decision], first: &[super::align::Token]) -> Recheck {
    let toks: Vec<&str> = first.iter().map(|t| t.key.as_str()).collect();
    let mut r = Recheck::default();
    for d in decisions {
        let (Some(a), Some(b)) = (&d.first_reading, &d.second_reading) else {
            r.not_found += 1;
            continue;
        };
        // A long passage is saved shortened (`… (209 words) …`): it can't be found again.
        if a[1].contains(" … (") || b[1].contains(" … (") {
            r.not_found += 1;
            continue;
        }
        let (before, after) = (keys(&a[0]), keys(&a[2]));
        let (old, right) = (keys(&a[1]), keys(&b[1]));
        // The words between the context; of several places (patent text repeats phrases),
        // the one closest to what was read there.
        let now = find_between(&toks, &before, &after, &[&old, &right]);
        let Some(now) = now else {
            r.not_found += 1;
            continue;
        };
        let judged_wrong = matches!(
            d.verdict.as_str(),
            "second" | "both_wrong" | "second_better"
        );
        let judged_right = matches!(d.verdict.as_str(), "first" | "first_better");
        if now == old {
            if judged_wrong {
                r.still_wrong += 1;
            } else if judged_right {
                r.kept += 1;
            }
        } else if judged_right {
            r.broken += 1;
        } else if matches!(d.verdict.as_str(), "second" | "second_better") && now == right {
            r.fixed += 1;
        } else {
            r.changed += 1;
        }
    }
    r
}

/// The words between `before` and `after` in `toks` (at most 40), where both occur in order;
/// of several such places, the one whose words are closest to one of `readings`.
fn find_between(
    toks: &[&str],
    before: &[String],
    after: &[String],
    readings: &[&Vec<String>],
) -> Option<Vec<String>> {
    if before.is_empty() && after.is_empty() {
        return None;
    }
    let mut best: Option<(usize, Vec<String>)> = None;
    for i in 0..=toks.len().saturating_sub(before.len()) {
        if !before
            .iter()
            .enumerate()
            .all(|(k, w)| toks.get(i + k) == Some(&w.as_str()))
        {
            continue;
        }
        let start = i + before.len();
        for len in 0..=40 {
            let j = start + len;
            if j + after.len() > toks.len() {
                break;
            }
            if after
                .iter()
                .enumerate()
                .all(|(k, w)| toks[j + k] == w.as_str())
            {
                let found: Vec<String> = toks[start..j].iter().map(|s| s.to_string()).collect();
                let joined = found.join(" ");
                let distance = readings
                    .iter()
                    .map(|r| crate::eval::levenshtein(&r.join(" "), &joined))
                    .min()
                    .unwrap_or(0);
                if best.as_ref().is_none_or(|b| distance < b.0) {
                    best = Some((distance, found));
                }
                break;
            }
        }
    }
    best.map(|b| b.1)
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

/// A side's errors estimated by discrepancy pattern: each decided pattern's share of errors
/// times its size, an undecided pattern its kind's share (or the pooled one) times its size;
/// the interval from the effective number of decided samples (`patterns::effective_n`).
fn by_pattern(
    c: &Comparison,
    verdicts: &[(usize, String)],
    by_kind: &[(Kind, Counts, usize)],
    pooled: Counts,
    wrong: fn(&Counts) -> usize,
) -> Estimate {
    use super::patterns::{effective_n, pattern, sizes};
    let al = &c.alignment;
    let total = al.differences.len();
    let sizes = sizes(al);
    let mut per: std::collections::HashMap<String, Counts> = Default::default();
    let mut seen = std::collections::HashSet::new();
    for (i, v) in verdicts {
        let Some(d) = al.differences.get(*i) else {
            continue;
        };
        if !seen.insert(*i) {
            continue;
        }
        let e = per.entry(pattern(al, d)).or_default();
        match v.as_str() {
            "first" | "first_better" => e.first += 1,
            "second" | "second_better" => e.second += 1,
            "both_wrong" => e.both += 1,
            "bad_snippet" => e.bad_snippet += 1,
            "both_imperfect" => e.both_imperfect += 1,
            _ => e.unsure += 1,
        }
    }
    let pooled_share = if pooled.decided() > 0 {
        wrong(&pooled) as f64 / pooled.decided() as f64
    } else {
        0.0
    };
    let kind_share = |k: Kind| {
        by_kind
            .iter()
            .find(|(x, ..)| *x == k)
            .filter(|(_, c, _)| c.decided() > 0)
            .map_or(pooled_share, |(_, c, _)| {
                wrong(c) as f64 / c.decided() as f64
            })
    };
    let mut errors = 0.0;
    let mut weights = Vec::new();
    let mut kinds: std::collections::HashMap<String, Kind> = Default::default();
    for d in &al.differences {
        kinds.entry(pattern(al, d)).or_insert(d.kind);
    }
    for (p, size) in &sizes {
        match per.get(p).filter(|c| c.decided() > 0) {
            Some(c) => {
                errors += *size as f64 * wrong(c) as f64 / c.decided() as f64;
                let w = *size as f64 / c.decided() as f64;
                weights.extend(std::iter::repeat_n(w, c.decided()));
            }
            None => errors += *size as f64 * kind_share(kinds[p]),
        }
    }
    let p = if total > 0 {
        errors / total as f64
    } else {
        0.0
    };
    let n = effective_n(&weights);
    let (_, lo, hi) = wilson_f(p * n, n);
    Estimate {
        share: (p, lo, hi),
        errors: (errors, lo * total as f64, hi * total as f64),
    }
}

/// Share k/n with its 95 % Wilson interval.
pub fn wilson(k: usize, n: usize) -> (f64, f64, f64) {
    wilson_f(k as f64, n as f64)
}

/// `wilson` for weighted counts (an effective number of samples).
pub fn wilson_f(k: f64, n: f64) -> (f64, f64, f64) {
    if n <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let z = 1.96_f64;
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
    fn decided_spots_are_found_again() {
        let toks = [
            "the",
            "device",
            "comprises",
            "a",
            "unit",
            "which",
            "detects",
            "taps",
        ];
        let w = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            find_between(
                &toks,
                &w(&["device", "comprises"]),
                &w(&["which", "detects"]),
                &[]
            ),
            Some(w(&["a", "unit"]))
        );
        assert_eq!(
            find_between(&toks, &w(&["nothing"]), &w(&["here"]), &[]),
            None
        );
        // A repeated context: the place closest to the reading wins.
        let rep = [
            "an",
            "die",
            "stromabwärtige",
            "kante",
            "an",
            "die",
            "stromaufwärtige",
            "kante",
        ];
        assert_eq!(
            find_between(
                &rep,
                &w(&["an", "die"]),
                &w(&["kante"]),
                &[&w(&["stromaufwartige"])]
            ),
            Some(w(&["stromaufwärtige"]))
        );
        let dec = |verdict: &str, old: &str, right: &str| Decision {
            difference: 1,
            kind: None,
            verdict: verdict.into(),
            first_reading: Some([
                "the device comprises".into(),
                old.into(),
                "which detects".into(),
            ]),
            second_reading: Some([
                "the device comprises".into(),
                right.into(),
                "which detects".into(),
            ]),
        };
        let t: Vec<super::super::align::Token> = toks
            .iter()
            .map(|k| super::super::align::Token {
                text: k.to_string(),
                key: k.to_string(),
                page: 0,
            })
            .collect();
        let r = recheck(
            &[
                dec("second", "a umit", "a unit"),
                dec("first", "a unit", "an unit"),
                dec("second", "an umit", "an unit"),
            ],
            &t,
        );
        assert_eq!((r.fixed, r.kept, r.changed), (1, 1, 1));
    }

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
            bad_snippet: 0,
            ..Default::default()
        };
        let by_kind = vec![(Kind::Character, c(8, 2), 100), (Kind::Word, c(2, 8), 20)];
        let e = estimate(&by_kind, c(10, 10), Counts::first_wrong, 120);
        assert!((e.errors.0 - 36.0).abs() < 1e-9);
        assert!((e.share.0 - 0.5).abs() < 1e-9);
    }
}
