//! Words OCR ran together (owner's review of an EP description against the EPO's XML: 40 of
//! okra's 114 errors): `Accordingto`, `adiagram`, `Inanimplementation`, `6is`, `16is`, and
//! `1s` for `is`. Split with the document's own evidence, as line-end hyphens are (ADR-0033):
//! a word is cut into two or three only where the document writes those words side by side
//! more often than joined ("according to", "a diagram"; OCR repeats its slip, `Forexample`
//! nine times) and the joined form is no English word (`into`, `another`, `cannot` stay); a
//! coined `tagmask` stays, as `tag mask` is never written. Only in English paragraphs: German writes many such pairs joined on
//! purpose (`indem`, `in dem`). A number run into an English word (`6is`) is split anywhere.
//! Pure functions.

use super::vocabulary;
use std::collections::HashMap;

/// Adjacent word pairs written inside a line in the document, lower-cased, without the
/// punctuation around them: the evidence that two words go side by side.
pub fn pair_counts<'a>(
    lines: impl IntoIterator<Item = &'a str>,
) -> HashMap<(String, String), usize> {
    let mut out: HashMap<(String, String), usize> = HashMap::new();
    for line in lines {
        let raw: Vec<&str> = line.split_whitespace().collect();
        for w in raw.windows(2) {
            // Side by side only with no punctuation between them (`et al. on` is no "al on").
            let ends_clean = w[0].chars().last().is_some_and(char::is_alphanumeric);
            let starts_clean = w[1].chars().next().is_some_and(char::is_alphanumeric);
            let (a, b) = (bare(w[0]), bare(w[1]));
            if ends_clean && starts_clean && !a.is_empty() && !b.is_empty() {
                *out.entry((a, b)).or_default() += 1;
            }
        }
    }
    out
}

/// A paragraph with its run-together words split. `words`: how often the document writes
/// each word (lower-cased, `fixups::word_counts`); `pairs`: `pair_counts`; `english`: the
/// paragraph is English (word splits only then).
pub fn repair(
    text: &str,
    words: &HashMap<String, usize>,
    pairs: &HashMap<(String, String), usize>,
    english: bool,
) -> String {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    // Words before a quantity (`between 1s and 2s`: seconds) or after one.
    const BEFORE_NUMBER: &[&str] = &[
        "between",
        "within",
        "after",
        "before",
        "for",
        "of",
        "every",
        "about",
        "than",
        "at",
        "in",
        "to",
        "over",
        "under",
        "approximately",
        "around",
        "least",
        "most",
        "first",
        "last",
        // `as if they were 1s` (binary ones), `all 1s`, `the 1s`.
        "were",
        "are",
        "be",
        "been",
        "all",
        "as",
        "a",
        "an",
        "the",
        "with",
        "and",
        "or",
    ];
    const AFTER_NUMBER: &[&str] = &["and", "or", "to", "later", "earlier"];
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    for (i, tok) in tokens.iter().enumerate() {
        let word_at =
            |k: usize| is_word(tokens[k]) && !BEFORE_NUMBER.contains(&bare(tokens[k]).as_str());
        // A word, or a reference numeral after one (`the button module 10 1s not`).
        let numeral = |k: usize| {
            let b = bare(tokens[k]);
            !b.is_empty() && b.len() <= 4 && b.chars().all(|c| c.is_ascii_digit())
        };
        let prev_word = i > 0 && (word_at(i - 1) || (i > 1 && numeral(i - 1) && word_at(i - 2)));
        let next_word = tokens
            .get(i + 1)
            .is_some_and(|t| is_word(t) && !AFTER_NUMBER.contains(&bare(t).as_str()));
        out.push(split_token(
            tok, words, pairs, english, prev_word, next_word,
        ));
    }
    out.join(" ")
}

/// A token's repair, its leading and trailing punctuation kept.
fn split_token(
    tok: &str,
    words: &HashMap<String, usize>,
    pairs: &HashMap<(String, String), usize>,
    english: bool,
    prev_word: bool,
    next_word: bool,
) -> String {
    let start = tok.find(|c: char| c.is_alphanumeric()).unwrap_or(tok.len());
    let end = tok.rfind(|c: char| c.is_alphanumeric()).map_or(start, |i| {
        i + tok[i..].chars().next().map_or(1, char::len_utf8)
    });
    if start >= end {
        return tok.to_string();
    }
    let (lead, core, trail) = (&tok[..start], &tok[start..end], &tok[end..]);
    if !core.chars().all(char::is_alphanumeric) {
        return tok.to_string();
    }
    // `1s` between words: `is` (the 1 is an i).
    if core == "1s" && prev_word && (next_word || trail.starts_with(['.', ',', ';'])) {
        return format!("{lead}is{trail}");
    }
    let fixed =
        number_word(core).or_else(|| english.then(|| split_words(core, words, pairs)).flatten());
    match fixed {
        Some(f) => format!("{lead}{f}{trail}"),
        None => tok.to_string(),
    }
}

/// `6is` → `6 is`: up to four digits run into an English word of two letters or more, not an
/// ordinal (`1st`, `2nd`, `3rd`, `4th`) or a unit-like ending.
fn number_word(core: &str) -> Option<String> {
    let digits = core.chars().take_while(char::is_ascii_digit).count();
    let rest = &core[digits..];
    if !(1..=4).contains(&digits) || rest.chars().count() < 2 {
        return None;
    }
    if !rest.chars().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    if ["st", "nd", "rd", "th", "s"].contains(&rest) {
        return None;
    }
    // Words that follow a figure or step number in patent text.
    const AFTER_NUMBER: &[&str] = &[
        "is",
        "are",
        "shows",
        "show",
        "illustrates",
        "and",
        "or",
        "of",
        "in",
        "to",
        "the",
        "a",
        "an",
        "has",
        "includes",
        "comprises",
        "may",
        "can",
        "which",
        "where",
        "wherein",
        "with",
        "for",
    ];
    AFTER_NUMBER
        .contains(&rest)
        .then(|| format!("{} {rest}", &core[..digits]))
}

/// `Accordingto` → `According to`, `Inanimplementation` → `In an implementation`: two or
/// three parts, each pair of neighbours written side by side elsewhere in the document; the
/// joined form neither English nor written that way elsewhere. Of several cuts, the one whose
/// pairs the document writes most often.
fn split_words(
    core: &str,
    words: &HashMap<String, usize>,
    pairs: &HashMap<(String, String), usize>,
) -> Option<String> {
    let lower = core.to_lowercase();
    // Not acronyms (`ISA`, `ATA`) or code identifiers (`stepSize`, `FramePacking`): a capital
    // after the first letter keeps the word whole.
    let capital_inside = core.chars().skip(1).any(char::is_uppercase);
    if core.chars().count() < 3
        || !core.chars().all(char::is_alphabetic)
        || capital_inside
        || vocabulary::english(&lower)
    {
        return None;
    }
    // The document's own count of the joined form: OCR repeats its slip (`Forexample` nine
    // times), so the split needs the separate words written more often than the joined.
    let joined = words.get(&lower).copied().unwrap_or(0);
    let chars: Vec<(usize, char)> = core.char_indices().collect();
    let cut = |k: usize| chars.get(k).map_or(core.len(), |c| c.0);
    let pair = |a: &str, b: &str| {
        pairs
            .get(&(a.to_lowercase(), b.to_lowercase()))
            .copied()
            .unwrap_or(0)
    };
    let mut best: Option<(usize, String)> = None;
    let n = chars.len();
    for i in 1..n {
        let (a, rest) = (&core[..cut(i)], &core[cut(i)..]);
        // Two parts.
        let p = pair(a, rest);
        // Never `or` at the end: `requestor`, `actuator` are words the list may lack.
        let or_end = rest.eq_ignore_ascii_case("or");
        if p > joined
            && !or_end
            && (function(a) || function(rest))
            && best.as_ref().is_none_or(|b| p > b.0)
        {
            best = Some((p, format!("{a} {rest}")));
        }
        // Three parts.
        for j in i + 1..n {
            let (b, c) = (&core[cut(i)..cut(j)], &core[cut(j)..]);
            let (p1, p2) = (pair(a, b), pair(b, c));
            // Every cut next to a function word (`In an implementation`).
            let cuts_ok = (function(a) || function(b)) && (function(b) || function(c));
            if p1 > joined && p2 > joined && cuts_ok && !c.eq_ignore_ascii_case("or") {
                let p = p1.min(p2);
                if best.as_ref().is_none_or(|x| p > x.0) {
                    best = Some((p, format!("{a} {b} {c}")));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// Short words OCR runs into their neighbours (`Accordingto`, `adiagram`, `beused`): a split
/// must have one of them on a side of every cut, so two content words stay joined
/// (`methylethyl`, `microinstructions`, `beamsplitter`).
fn function(w: &str) -> bool {
    const WORDS: &[&str] = &[
        "a", "an", "the", "of", "in", "on", "at", "to", "for", "by", "as", "is", "are", "be", "if",
        "it", "or", "and", "that", "this", "with", "from", "not", "can", "may", "has", "have",
        "was", "were", "et", "al", "so", "such", "some", "one", "each", "which", "when", "where",
    ];
    WORDS.contains(&w.to_lowercase().as_str())
}

fn is_word(t: &str) -> bool {
    bare(t).chars().any(char::is_alphabetic)
}

/// Lower case, without the punctuation around it.
fn bare(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evidence(text: &str) -> (HashMap<String, usize>, HashMap<(String, String), usize>) {
        let lines: Vec<&str> = text.lines().collect();
        (
            super::super::fixups::word_counts(lines.iter().copied()),
            pair_counts(lines.iter().copied()),
        )
    }

    #[test]
    fn run_together_words_are_split_with_evidence() {
        let (w, p) = evidence(
            "According to a first aspect, a method is provided.\nFIG. 3 is a diagram of the device.\nIn an implementation, in a case, the tagmask and the tagmask are compared.\nwe go into it",
        );
        assert_eq!(
            repair(
                "Accordingto a sixth aspect, FIG. 16is adiagram.",
                &w,
                &p,
                true
            ),
            "According to a sixth aspect, FIG. 16 is a diagram."
        );
        assert_eq!(
            repair("Inanimplementation, the sensor", &w, &p, true),
            "In an implementation, the sensor"
        );
        // Written more often joined than apart: stays.
        let (w2, p2) = evidence("for example\nforexample forexample");
        assert_eq!(repair("Forexample, a", &w2, &p2, true), "Forexample, a");
        let (w3, p3) = evidence("for example\nfor example\nforexample");
        assert_eq!(repair("Forexample, a", &w3, &p3, true), "For example, a");
        // English words, coined words the document writes, and German paragraphs stay.
        assert_eq!(repair("into the tagmask", &w, &p, true), "into the tagmask");
        assert_eq!(
            repair("Accordingto the method", &w, &p, false),
            "Accordingto the method"
        );
        // No evidence, no split.
        assert_eq!(
            repair("selflearning works", &w, &p, true),
            "selflearning works"
        );
    }

    #[test]
    fn numbers_and_one_s() {
        let (w, p) = evidence("nothing");
        assert_eq!(repair("FIG. 6is a view", &w, &p, false), "FIG. 6 is a view");
        assert_eq!(
            repair("the 1st and 2nd step, 10mm", &w, &p, true),
            "the 1st and 2nd step, 10mm"
        );
        assert_eq!(
            repair("the button 1s pressed", &w, &p, true),
            "the button is pressed"
        );
        assert_eq!(repair("the value 1s.", &w, &p, true), "the value is.");
        assert_eq!(
            repair("between 1s and 2s", &w, &p, true),
            "between 1s and 2s"
        );
    }

    #[test]
    fn acronyms_identifiers_compounds_and_quantities_stay() {
        let (w, p) =
            evidence("it is a method\nthe step size\nmethyl ethyl ester\nmethyl ethyl group\nIS A");
        assert_eq!(
            repair("the ISA and stepSize", &w, &p, true),
            "the ISA and stepSize"
        );
        assert_eq!(
            repair("1-methylethyl group", &w, &p, true),
            "1-methylethyl group"
        );
        assert_eq!(
            repair("as if they were 1s. For", &w, &p, true),
            "as if they were 1s. For"
        );
    }
}
