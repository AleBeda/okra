//! Roman numerals OCR misread (owner's review of EP 0 014 057 B1: formula numbers `Il`,
//! `Ill`, `Vil`, `VIll`, `X|`, `iX`; `Chapter Il` in an EP description). A token of `I V X`
//! with `l`, `i` or `|` among them becomes the numeral when the result is valid (I to XXXIX)
//! and the context numbers things: after a word such as *formula*, *compound*, *example*,
//! *table*, *chapter* (also German and French), in a list continuing such a numeral (`formula
//! Il, lll, IV or V`), or alone in brackets (`(Ill)`). A `1` is never read as `I` (`axis X1`,
//! `between V1 and M1` are variables), and French `Il` ("he") starts sentences, so a bare
//! `Il` elsewhere stays. Pure functions.

/// Words after which a Roman numeral numbers something (lower case, without punctuation).
const BEFORE: &[&str] = &[
    "formula",
    "formulae",
    "formulas",
    "compound",
    "compounds",
    "example",
    "examples",
    "table",
    "tables",
    "chapter",
    "chapters",
    "scheme",
    "schemes",
    "step",
    "steps",
    "type",
    "types",
    "group",
    "groups",
    "part",
    "parts",
    "phase",
    "class",
    "classes",
    "series",
    "structure",
    "structures",
    "embodiment",
    "volume",
    "vol",
    "section",
    "annex",
    "appendix",
    "level",
    "stage",
    "mode",
    "case",
    "cases",
    "figure",
    "fig",
    "claim",
    // German.
    "formel",
    "formeln",
    "verbindung",
    "verbindungen",
    "beispiel",
    "beispiele",
    "tabelle",
    "kapitel",
    "schema",
    "stufe",
    "teil",
    "gruppe",
    // French.
    "formule",
    "formules",
    "composé",
    "composés",
    "exemple",
    "exemples",
    "tableau",
    "chapitre",
    "schéma",
    "étape",
    "partie",
    "groupe",
];

/// Words that join numerals in a list.
const JOIN: &[&str] = &["and", "or", "to", "und", "oder", "bis", "et", "ou", "à"];

/// The numeral `t` reads as, with `l`, `i`, `|` taken for `I`, if valid (I–XXXIX) and
/// different from `t`; `None` for a `1` in it or a token that is already right.
fn numeral(t: &str) -> Option<String> {
    if t.is_empty() || t.len() > 6 || t.contains('1') {
        return None;
    }
    // Not `L` (`type L`, `(IL)` for Israel); not a lowercase numeral, which is right as read
    // (`(iii)`, `step i)`).
    if !t.chars().all(|c| "IVXli|ivx".contains(c)) || t.chars().all(|c| "ivx".contains(c)) {
        return None;
    }
    let up: String = t
        .chars()
        .map(|c| match c {
            'l' | 'L' | 'i' | '|' => 'I',
            'v' => 'V',
            'x' => 'X',
            c => c,
        })
        .collect();
    (valid(&up) && up != t).then_some(up)
}

/// A Roman numeral from I to XXXIX.
fn valid(s: &str) -> bool {
    let tens = s.chars().take_while(|&c| c == 'X').count();
    let rest = &s[tens..];
    tens <= 3
        && !s.is_empty()
        && matches!(
            rest,
            "" | "I" | "II" | "III" | "IV" | "V" | "VI" | "VII" | "VIII" | "IX"
        )
}

/// `t` without the brackets and punctuation around it: (leading, core, trailing).
fn split(t: &str) -> (&str, &str, &str) {
    let start = t
        .find(|c: char| c.is_alphanumeric() || c == '|')
        .unwrap_or(t.len());
    let end = t
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_alphanumeric() || *c == '|')
        .map_or(start, |(i, c)| i + c.len_utf8());
    (&t[..start], &t[start..end.max(start)], &t[end.max(start)..])
}

/// A paragraph with its misread Roman numerals repaired.
pub fn repair(text: &str) -> String {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    // The last numeral in a numbering context, and whether a list may continue after it.
    let mut listing = false;
    for (i, t) in tokens.iter().enumerate() {
        let (lead, core, trail) = split(t);
        let prev = i.checked_sub(1).map(|j| tokens[j]);
        let prev_word = prev.map(|p| split(p).1.to_lowercase()).unwrap_or_default();
        let after_word = prev.is_some_and(|p| !p.ends_with([',', ';', '.', ':']))
            && BEFORE.contains(&prev_word.as_str());
        let in_brackets = lead.ends_with('(') && trail.starts_with(')');
        let context = after_word || listing || in_brackets;
        // Without a capital or `|` (`il`, `lll`), only in a list: French `exemple il`.
        let capital = core.chars().any(|c| "IVX|".contains(c));
        let fixed = if context && (capital || listing) {
            numeral(core)
        } else {
            None
        };
        let is_numeral =
            fixed.is_some() || (valid(core) && core.chars().all(|c| "IVX".contains(c)));
        match fixed {
            Some(n) if !(in_brackets && n == "I") => out.push(format!("{lead}{n}{trail}")),
            _ => out.push((*t).to_string()),
        }
        // A list goes on after a numeral in context (`Il, lll, IV or V`), across a join word.
        let joined = JOIN.contains(&core.to_lowercase().as_str());
        listing = (is_numeral && context && (trail.ends_with(',') || trail.is_empty()))
            || (joined && listing);
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formula_numbers_and_lists() {
        assert_eq!(
            repair("the formula Il, Ill, IV, or V"),
            "the formula II, III, IV, or V"
        );
        assert_eq!(
            repair("the formula Il, lll, IV or"),
            "the formula II, III, IV or"
        );
        assert_eq!(
            repair("of the formula Vil may be"),
            "of the formula VII may be"
        );
        assert_eq!(
            repair("of the formula VIll may be"),
            "of the formula VIII may be"
        );
        assert_eq!(repair("of the formula X| with"), "of the formula XI with");
        assert_eq!(
            repair("of the formula iX in the"),
            "of the formula IX in the"
        );
        assert_eq!(repair("see Chapter Il of the"), "see Chapter II of the");
        assert_eq!(repair("compound (Ill) was"), "compound (III) was");
    }

    #[test]
    fn other_tokens_stay() {
        for t in [
            "Il désire que la vitre",
            "[0018] Il est possible",
            "a coil axis X1. For",
            "the lenses between V1 and M1,",
            "sSX = iX +x/2",
            "formula 11, IV",
            "illustrated in Fig. 1 and ill health",
            "formula I is",
            "wherein (iii) the",
            "and (iv) step i) east-west (x)",
            "Tel Aviv (IL).",
            "type L, Annex L",
            "par exemple il faut",
        ] {
            assert_eq!(repair(t), t, "{t}");
        }
    }
}
