//! Formula leftovers in chemistry text (owner's review of EP 0 014 057 B1): the R-group label
//! `R5` read with `S` (`NHRS`, `RS`, `NCORS` for `NHR⁵`, `R⁵`, `NCOR⁵`), a subscript 2 after
//! `SO`, `CO`, `NO` read as a comma (`NSO,R3`, `NNO,,` for `NSO₂R3`, `NNO₂,`), and dashes in
//! formula chains (`—A—-B` for `-A-B`). Only in documents that read as chemistry. Pure
//! functions.

/// How the document writes the label R5, if it does: `R⁵`, `R₅` or `R5` (the most frequent;
/// `counts`: the document's words, lower-cased).
pub fn r5_form(counts: &std::collections::HashMap<String, usize>) -> Option<&'static str> {
    [("r⁵", "R⁵"), ("r₅", "R₅"), ("r5", "R5")]
        .iter()
        .filter_map(|(k, form)| counts.get(*k).map(|n| (*n, *form)))
        .max_by_key(|(n, _)| *n)
        .map(|(_, form)| form)
}

/// A token's core with `S` read for the `5` of R5 put right: `RS`, or `R S` after up to three
/// group letters (`NHRS`, `NCORS`); `r5`: how the document writes R5.
fn r5(core: &str, r5: &str) -> Option<String> {
    let head = core.strip_suffix("RS")?;
    (head.len() <= 3 && head.chars().all(|c| "NHCOS".contains(c))).then(|| format!("{head}{r5}"))
}

/// Commas read for a subscript 2 after `SO`, `CO`, `NO` inside a formula: followed by more of
/// the formula (`NSO,R3`, `NCO,R`, `NSO,CH3`), or after `NO` by a second comma (`NNO,,`,
/// `CHNO,,`); not `CO,,`, which may be `CO₃` (`K,CO,,` is K₂CO₃).
fn subscript_two(core: &str) -> String {
    let chars: Vec<char> = core.chars().collect();
    let mut out = String::with_capacity(core.len());
    for i in 0..chars.len() {
        let after_oxide = i >= 2 && chars[i - 1] == 'O' && "SCN".contains(chars[i - 2]);
        let formula_follows = after_oxide
            && chars.get(i + 1).is_some_and(|c| {
                c.is_ascii_uppercase() || *c == '(' || (*c == ',' && chars[i - 2] == 'N')
            });
        if chars[i] == ',' && after_oxide && formula_follows {
            out.push('₂');
        } else {
            out.push(chars[i]);
        }
    }
    out
}

/// A formula chain of single group letters joined by dashes (`—A—-B`, `H—-A—`, `A———B`):
/// each run of dashes a single hyphen.
fn chain(t: &str) -> Option<String> {
    let dash = |c: char| "—–-".contains(c);
    if !t.chars().any(dash) || !t.chars().all(|c| dash(c) || c.is_ascii_uppercase()) {
        return None;
    }
    // Letters stand alone between dashes (no words).
    let letters: Vec<&str> = t.split(dash).filter(|s| !s.is_empty()).collect();
    if letters.len() < 2 || letters.iter().any(|l| l.len() > 1) {
        return None;
    }
    let mut out = String::new();
    let mut last_dash = false;
    for c in t.chars() {
        if dash(c) {
            if !last_dash {
                out.push('-');
            }
            last_dash = true;
        } else {
            out.push(c);
            last_dash = false;
        }
    }
    (out != t).then_some(out)
}

/// A paragraph of a chemistry document with these leftovers repaired; `r5_form`: how the
/// document writes R5 (`None`: no R5, `RS` stays, as in `(RS)` configurations).
pub fn repair(text: &str, r5_form: Option<&str>) -> String {
    text.split_whitespace()
        .map(|t| {
            if let Some(c) = chain(t) {
                return c;
            }
            let start = t.find(|c: char| c.is_alphanumeric()).unwrap_or(t.len());
            let end = t
                .char_indices()
                .rev()
                .find(|(_, c)| c.is_alphanumeric())
                .map_or(start, |(i, c)| i + c.len_utf8());
            if start >= end {
                return t.to_string();
            }
            // The core keeps inner commas; trailing ones count for `NNO,,`.
            let (lead, core, trail) = (&t[..start], &t[start..end], &t[end..]);
            let joined = format!("{core}{trail}");
            let sub = subscript_two(&joined);
            if sub != joined {
                return format!("{lead}{sub}");
            }
            // Not `(RS)`: a configuration (racemic), whatever the document's labels.
            let bracketed = lead.ends_with('(') && trail.starts_with(')');
            if let Some(form) = r5_form
                && !bracketed
                && let Some(fixed) = r5(core, form)
            {
                return format!("{lead}{fixed}{trail}");
            }
            t.to_string()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reviews_leftovers() {
        let r = |t: &str| repair(t, Some("R⁵"));
        assert_eq!(r("NHRS"), "NHR⁵");
        assert_eq!(r("RS,"), "R⁵,");
        assert_eq!(r("NCORS"), "NCOR⁵");
        assert_eq!(r("NSO,R3"), "NSO₂R3");
        assert_eq!(r("NCO,R"), "NCO₂R");
        assert_eq!(r("NNO,,"), "NNO₂,");
        assert_eq!(r("CHNO,,"), "CHNO₂,");
        assert_eq!(r("—A—-B"), "-A-B");
        assert_eq!(r("H—-A—"), "H-A-");
        assert_eq!(r("A———B"), "A-B");
    }

    #[test]
    fn other_tokens_stay() {
        for t in [
            "K,CO,,", "Na,CO,;", "(RS)", "NO, NO2", "CO, and", "B-Ala", "—", "A—", "MARS", "NHRS",
        ] {
            assert_eq!(repair(t, None), t, "{t}");
        }
        assert_eq!(repair("MARS ABS", Some("R5")), "MARS ABS");
        assert_eq!(repair("the (RS) form", Some("R⁵")), "the (RS) form");
    }
}
