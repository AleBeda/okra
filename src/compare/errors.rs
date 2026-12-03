//! The first text's errors, grouped by cause (`okra compare --errors FILE`, owner: a work
//! list for improving okra). With decisions from the review page, the errors are the
//! differences judged "second right" or "both wrong"; without, automatic hints: differences
//! where the first text has a word that is not English and the second one that is (`typicaily`
//! / `typically`), likely errors of the first. Each error gets a cause (a character confusion
//! for a one-character slip: `l→i`, `ü→ii`, `case s→S`; else its kind) and a region (front
//! page, claims, description), and the causes come most frequent first, with examples.

use super::Comparison;
use super::align::{Difference, Kind, Token};
use super::report::context_parts;
use crate::pipeline::repair::vocabulary;
use std::collections::HashMap;
use std::fmt::Write;

/// One error of the first text.
pub struct Spot {
    pub cause: String,
    pub region: &'static str,
    pub page: String,
    pub first: String,
    pub second: String,
    pub context: String,
}

/// Where the errors come from.
#[derive(Clone, Copy, PartialEq)]
pub enum Source {
    Review,
    Hints,
}

/// The first text's errors: from the verdicts (difference index → verdict) when given, else
/// the automatic hints.
pub fn collect(c: &Comparison, verdicts: Option<&[(usize, String)]>) -> (Source, Vec<Spot>) {
    let al = &c.alignment;
    let mut out = Vec::new();
    let source = if verdicts.is_some() {
        Source::Review
    } else {
        Source::Hints
    };
    let wrong: Vec<usize> = match verdicts {
        Some(v) => v
            .iter()
            .filter(|(_, verdict)| verdict == "second" || verdict == "both_wrong")
            .map(|(i, _)| *i)
            .collect(),
        None => (0..al.differences.len())
            .filter(|&i| hint(&al.differences[i], &al.tokens))
            .collect(),
    };
    for i in wrong {
        let Some(d) = al.differences.get(i) else {
            continue;
        };
        let words = |side: usize, r: &std::ops::Range<usize>| {
            al.tokens[side][r.clone()]
                .iter()
                .map(|t| t.text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let (before, _, after) = context_parts(&al.tokens[0], &d.a);
        let page = al.tokens[0]
            .get(d.a.start.min(al.tokens[0].len().saturating_sub(1)))
            .map(|t| c.cleaned[0].pages[t.page].0.clone())
            .unwrap_or_default();
        out.push(Spot {
            cause: cause(d, &al.tokens),
            region: region(&al.tokens[0], d.a.start, &page, &c.cleaned[0]),
            page,
            first: words(0, &d.a),
            second: words(1, &d.b),
            context: format!("{before} … {after}"),
        });
    }
    (source, out)
}

/// A likely error of the first text: a character slip or a few words where the first has a
/// non-English word and the second only English ones (the second's word list check is what
/// makes it likely; coined words of a patent are rarely an OCR slip away from English).
fn hint(d: &Difference, tokens: &[Vec<Token>; 2]) -> bool {
    if !matches!(d.kind, Kind::Character | Kind::Word | Kind::Split) {
        return false;
    }
    let english = |t: &Token| {
        let w = t.key.to_lowercase();
        w.chars().any(|c| c.is_ascii_digit()) || vocabulary::english(&w)
    };
    let a = &tokens[0][d.a.clone()];
    let b = &tokens[1][d.b.clone()];
    !a.is_empty() && !b.is_empty() && a.iter().any(|t| !english(t)) && b.iter().all(english)
}

/// The cause: the character confusion of a one-word slip, else the kind.
fn cause(d: &Difference, tokens: &[Vec<Token>; 2]) -> String {
    if d.kind == Kind::Character && d.a.len() == 1 && d.b.len() == 1 {
        let a = &tokens[0][d.a.start].key;
        let b = &tokens[1][d.b.start].key;
        return confusion(b, a);
    }
    d.kind.name().to_string()
}

/// What turned `right` into `wrong`: the part between their common beginning and end
/// (`typically` / `typicaily`: `l→i`); `case s→S` when only case differs.
pub fn confusion(right: &str, wrong: &str) -> String {
    let r: Vec<char> = right.chars().collect();
    let w: Vec<char> = wrong.chars().collect();
    let pre = r.iter().zip(&w).take_while(|(x, y)| x == y).count();
    let suf = r[pre..]
        .iter()
        .rev()
        .zip(w[pre..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let rm: String = r[pre..r.len() - suf].iter().collect();
    let wm: String = w[pre..w.len() - suf].iter().collect();
    let shown = |s: &str| {
        if s.is_empty() {
            "∅".to_string()
        } else {
            s.to_string()
        }
    };
    if rm.to_lowercase() == wm.to_lowercase() {
        format!("case {}→{}", shown(&rm), shown(&wm))
    } else {
        format!("{}→{}", shown(&rm), shown(&wm))
    }
}

/// Front page, claims or description: the first page is the front page; a place with a
/// claim word near it (`claimed in claim`, `Anspruch`, `revendication`) is in the claims.
fn region(toks: &[Token], at: usize, page: &str, cleaned: &super::clean::Cleaned) -> &'static str {
    if cleaned.pages.first().is_some_and(|p| p.0 == page) {
        return "front page";
    }
    let from = at.saturating_sub(40);
    let to = (at + 40).min(toks.len());
    let claims = toks[from..to].iter().any(|t| {
        let k = t.key.to_lowercase();
        k == "claim" || k == "claims" || k.starts_with("anspruch") || k.starts_with("revendication")
    });
    if claims { "claims" } else { "description" }
}

/// The work list: causes most frequent first, each with its regions and examples; then every
/// error, tab-separated (cause, region, page, first, second, context).
pub fn report(source: Source, spots: &[Spot], label: &str) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "# okra compare --errors: {} errors of {} ({})",
        spots.len(),
        label,
        match source {
            Source::Review => "judged wrong on the review page",
            Source::Hints => "automatic hints: a non-word where the other text has an English word",
        }
    );
    let mut by: HashMap<&str, Vec<&Spot>> = HashMap::new();
    for sp in spots {
        by.entry(sp.cause.as_str()).or_default().push(sp);
    }
    let mut causes: Vec<(&str, Vec<&Spot>)> = by.into_iter().collect();
    causes.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
    let _ = writeln!(s, "#\n# causes, most frequent first:");
    for (cause, list) in &causes {
        let mut regions: HashMap<&str, usize> = HashMap::new();
        for sp in list {
            *regions.entry(sp.region).or_default() += 1;
        }
        let mut regions: Vec<(&str, usize)> = regions.into_iter().collect();
        regions.sort_by_key(|r| std::cmp::Reverse(r.1));
        let examples: Vec<String> = list
            .iter()
            .take(4)
            .map(|sp| format!("{} / {}", sp.first, sp.second))
            .collect();
        let _ = writeln!(
            s,
            "# {:>4}  {:<22} {}  e.g. {}",
            list.len(),
            cause,
            regions
                .iter()
                .map(|(r, n)| format!("{r} {n}"))
                .collect::<Vec<_>>()
                .join(", "),
            examples.join("; ")
        );
    }
    let _ = writeln!(s, "#\ncause\tregion\tpage\tfirst\tsecond\tcontext");
    for (_, list) in &causes {
        for sp in list {
            let _ = writeln!(
                s,
                "{}\t{}\t{}\t{}\t{}\t{}",
                sp.cause,
                sp.region,
                sp.page,
                tab(&sp.first),
                tab(&sp.second),
                tab(&sp.context)
            );
        }
    }
    s
}

fn tab(s: &str) -> String {
    s.replace(['\t', '\n'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confusions_name_what_changed() {
        assert_eq!(confusion("typically", "typicaily"), "l→i");
        assert_eq!(confusion("übertragen", "ibertragen"), "ü→i");
        assert_eq!(confusion("unterdrücken", "unterdriicken"), "ü→ii");
        assert_eq!(confusion("said", "Said"), "case s→S");
        assert_eq!(confusion("10", "70"), "1→7");
        assert_eq!(confusion("claims", "claim"), "s→∅");
    }
}
