//! Non-prose spots read again with PaddleOCR (ADR-0105, owner: Tesseract for prose, PaddleOCR
//! where Tesseract is weak). Tesseract's English model has no Greek letters and reads symbol
//! names letter by letter: `Δt2` → `At2`, `δ3` → `63`, `Ar1` → `Arl`, `0.5×(δ1+δ2)` →
//! `0.5%(061+062)`. A line with a word Tesseract has likely misread (`spot_line`) is read again
//! by PaddleOCR's PP-OCRv5 Latin recogniser, and the two readings are merged word by word
//! (`merge`): PaddleOCR's word replaces Tesseract's only where Tesseract's is a suspect symbol
//! word or has odd marks, okra hasn't repaired it already, and the two are close; plain-letter
//! words and clean numbers stay Tesseract's, so PaddleOCR's own slips don't come in. Pure
//! functions.

use super::vocabulary;
use similar::{Algorithm, DiffOp, capture_diff_slices};

/// A word without the punctuation around it.
fn core(w: &str) -> &str {
    w.trim_matches(|c: char| !c.is_alphanumeric())
}

/// A word Tesseract has likely misread as a symbol (owner's review: what goes wrong, not every
/// symbol name, most of which it reads right): a `1` read as `l` or `I` in a symbol name
/// (`Sgl`, `Arl`, `Cml`, `FI1`, `Rgl1`), `Δt` read as `At` (`At2`, `Atl`), an operator between
/// operands (`0.1xT1`, `0.5%(81+02)`, `f3xA1+f4xA2`), or a currency sign or brace inside a
/// symbol (`N¢`, `€3`, `{4`).
pub fn symbol_token(w: &str) -> bool {
    let c = core(w);
    if c.is_empty() {
        return false;
    }
    let english = || vocabulary::english(&c.to_lowercase());
    let chars: Vec<char> = c.chars().collect();
    // `Δt` as `At`: `At2`, `Atl`, `At3.`
    if chars.len() >= 3
        && chars[0] == 'A'
        && chars[1] == 't'
        && chars[2..]
            .iter()
            .all(|ch| ch.is_ascii_digit() || *ch == 'l')
    {
        return true;
    }
    // A 1 as l or I in a symbol name: `l` ending a three-letter name (`Sgl`, `Arl`, `Cml`)
    // or a two-letter one (`El`, not `Al`: aluminium); `l` or `I` before digits (`Rgl1`,
    // `FI1`, `Ssl1`). Not an English word.
    let n = chars.len();
    let cap = chars[0].is_uppercase();
    let l_end = cap
        && chars[n - 1] == 'l'
        && ((n == 3 && chars[1].is_lowercase()) || (n == 2 && chars[0] != 'A'));
    let before_digits = cap
        && n <= 6
        && (1..n).any(|k| {
            matches!(chars[k], 'l' | 'I')
                && k + 1 < n
                && chars[k + 1..].iter().all(char::is_ascii_digit)
                && chars[1..k].iter().all(|c| c.is_lowercase() || *c == 'F')
        });
    if (l_end || before_digits) && !english() {
        return true;
    }
    // Micrometres read as `um` or `jum` after a number (`3um`, `1,1jum`): `μm`.
    let digits_end = chars
        .iter()
        .position(|ch| !(ch.is_ascii_digit() || *ch == ',' || *ch == '.'));
    if let Some(k) = digits_end
        && k > 0
        && matches!(chars[k..].iter().collect::<String>().as_str(), "um" | "jum")
    {
        return true;
    }
    // An operator between operands.
    let all: Vec<char> = w.chars().collect();
    let operator = (0..all.len().saturating_sub(2)).any(|k| {
        let t = &all[k..k + 3];
        let operand = |ch: char| ch.is_alphanumeric() || ch == '(' || ch == ')';
        // `x` for `×` only after a digit and before a letter followed later by a digit or a
        // capital (`0.1xT1`, `e2xh2`), not in words or sizes (`10x`, `max`).
        let times = t[1] != 'x'
            || (t[0].is_ascii_digit()
                && t[2].is_alphabetic()
                && all[k + 2..]
                    .iter()
                    .any(|c| c.is_ascii_digit() || c.is_uppercase()));
        operand(t[0])
            && matches!(t[1], '×' | '%' | '+' | '=' | 'x')
            && operand(t[2])
            && times
            && (t[1] != '%' || t[2] == '(')
    });
    if operator {
        return true;
    }
    // A currency sign or brace beside a letter or digit in a short token: `N¢`, `€3`, `{4`.
    all.len() <= 6
        && all.windows(2).any(|t| {
            (matches!(t[0], '¢' | '€' | '£' | '{' | '}') && t[1].is_alphanumeric())
                || (t[0].is_alphanumeric() && matches!(t[1], '¢' | '€' | '£'))
        })
}

/// A line to read again: one with a symbol-like word.
pub fn spot_line<'a>(words: impl IntoIterator<Item = &'a str>) -> bool {
    words.into_iter().any(symbol_token)
}

/// PaddleOCR's notation folded to okra's: the increment sign `∆` it writes for Greek `Δ`.
pub fn normalise(w: &str) -> String {
    w.replace('∆', "Δ")
}

/// A word PaddleOCR may replace: a suspect symbol word, or one with odd marks (`0.5%(061+062),`,
/// `/=8.42`, `612¢)`); never one of plain letters (`mumber`, `ESD`, `II`) or a clean number or
/// symbol name (`E1`, `220`): PaddleOCR's own slips came in there; nor one okra already repaired
/// (sub- and superscripts: `log₂(4`, `C₁-C₆`, `R⁵`) or whose sub- or superscripts its glyph
/// repairs read (`Ci-Cs`, `R’`).
fn replaceable(w: &str) -> bool {
    let marked = w
        .chars()
        .any(|c| ('₀'..='₉').contains(&c) || "⁰¹²³⁴⁵⁶⁷⁸⁹".contains(c));
    if marked
        || super::subscripts::candidate(w)
        || super::superscripts::candidate(w)
        || w.starts_with("log")
    {
        return false;
    }
    // Clean numbers and symbol names Tesseract reads right (`E1`, `220`, `3.6`) stay: only
    // suspects and words with odd marks are PaddleOCR's to replace.
    symbol_token(w) || w.chars().any(|c| "¢€£{}|%×=+/#*@‘’<>".contains(c))
}

/// PaddleOCR reads a Greek letter where Tesseract has one digit or letter, the rest the same
/// (`82,` / `δ2,`, `63` / `δ3`): Tesseract's English model has no Greek letters.
fn greek_for(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    a.len() == b.len()
        && a.iter()
            .zip(&b)
            .filter(|(x, y)| x != y)
            .all(|(x, y)| x.is_alphanumeric() && ('\u{391}'..='\u{3C9}').contains(y))
        && a.iter().zip(&b).filter(|(x, y)| x != y).count() == 1
        && !super::superscripts::candidate(&a.iter().collect::<String>())
}

/// PaddleOCR's reading of a word is believable: it keeps every English word Tesseract read in
/// it (`MeOH=methanol;` read `methano1` by the small model), and brings no character outside
/// letters, digits, ordinary punctuation, Greek and the usual math signs (`^{^{2+}$`, `nrı1`,
/// `x¿`, `€4` were its slips).
fn believable(tess: &str, paddle: &str) -> bool {
    let kept = tess
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() >= 3 && vocabulary::english(&w.to_lowercase()))
        .all(|w| paddle.contains(w));
    let allowed = |c: char| {
        c.is_ascii() && !matches!(c, '^' | '$' | '{' | '}' | '\\' | '~' | '`')
            || ('\u{391}'..='\u{3C9}').contains(&c)
            || "×√±²³¹μ≈°≤≥′·−–—’‘“”".contains(c)
            || tess.contains(c)
    };
    kept && paddle.chars().all(allowed)
}

/// Two readings of one word close enough to be the same word read differently (`At2`/`Δt2`,
/// `63`/`δ3`, `elxhl,`/`e1×h1,`).
fn close(a: &str, b: &str) -> bool {
    let n = a.chars().count().max(b.chars().count());
    crate::eval::levenshtein(a, b) <= (n / 2).max(2)
}

/// Tesseract's words of a line with PaddleOCR's in its non-prose places; `None` when nothing
/// changes. Segments that differ in word count are taken from PaddleOCR only when none of
/// Tesseract's words there is prose (`0.5%(061+062),` → `0.5×(δ1+δ2),`).
pub fn merge(tess: &[String], paddle: &[String]) -> Option<Vec<String>> {
    let paddle: Vec<String> = paddle.iter().map(|w| normalise(w)).collect();
    let key = |w: &String| core(w).to_lowercase();
    let ka: Vec<String> = tess.iter().map(key).collect();
    let kb: Vec<String> = paddle.iter().map(key).collect();
    let mut out: Vec<String> = Vec::with_capacity(tess.len());
    let mut changed = false;
    for op in capture_diff_slices(Algorithm::Myers, &ka, &kb) {
        match op {
            DiffOp::Equal { old_index, len, .. } => {
                out.extend_from_slice(&tess[old_index..old_index + len]);
            }
            DiffOp::Delete {
                old_index, old_len, ..
            } => {
                out.extend_from_slice(&tess[old_index..old_index + old_len]);
            }
            DiffOp::Insert { .. } => {}
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                let t = &tess[old_index..old_index + old_len];
                let p = &paddle[new_index..new_index + new_len];
                if old_len == new_len {
                    for (a, b) in t.iter().zip(p) {
                        if a != b
                            && believable(a, b)
                            && ((replaceable(a) && close(a, b)) || greek_for(a, b))
                        {
                            out.push(b.clone());
                            changed = true;
                        } else {
                            out.push(a.clone());
                        }
                    }
                } else if new_len >= old_len
                    && t.iter().all(|w| replaceable(w))
                    && close(&t.join(" "), &p.join(" "))
                    && believable(&t.join(" "), &p.join(" "))
                {
                    out.extend_from_slice(p);
                    changed = true;
                } else {
                    out.extend_from_slice(t);
                }
            }
        }
    }
    changed.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn symbol_tokens_are_found() {
        for t in [
            "At2",
            "Atl",
            "At3.",
            "Arl",
            "Sgl",
            "Rgl1,",
            "FI1.",
            "Cml,",
            "0.1xT1,",
            "0.5%(81+02),",
            "e2xh2,",
            "3um",
            "1,1jum.",
            "N¢",
            "€3,",
            "{4",
        ] {
            assert!(symbol_token(t), "{t}");
        }
        // Symbol names Tesseract reads right, and words.
        for t in [
            "the", "device", "10", "[0012]", "FIG.", "Sg3", "k6", "Rg11,", "110A", "S310", "All",
            "Ill", "At", "50%", "1990", "II", "II:", "Appl.", "Al",
        ] {
            assert!(!symbol_token(t), "{t}");
        }
    }

    #[test]
    fn paddle_replaces_only_non_prose() {
        let t = w("and Atl is less than a duration threshold TiTh31, the devlce");
        let p = w("and ∆t1 is less than a duration threshold TiTh31, the device");
        // The symbol word is replaced (Greek normalised); plain letters stay (`devlce`).
        assert_eq!(
            merge(&t, &p).unwrap().join(" "),
            "and Δt1 is less than a duration threshold TiTh31, the devlce"
        );
        // okra's own repairs and plain words stay; no word is lost.
        let t = w("MeOH=methanol; 1+1-(1+K)e*r? nr1=1,499; xi=2");
        let p = w("MeOH=methano1; 1+√1-(1+K)^{^{2+}$ nrı1=1,499; x¿=2");
        assert_eq!(merge(&t, &p), None);
        let t = w("E1 220 3.6 74 R’—N=C=D.");
        let p = w("Ei 22D 3.5 7) R—N=C=D.");
        assert_eq!(merge(&t, &p), None);
        let t = w("log₂(4 mumber (ESD) NCHROIF ATTNFI II: Appl.");
        let p = w("log2(4 mber (ESI) Il: App1.");
        assert_eq!(merge(&t, &p), None);
        // Prose differing: Tesseract's stays.
        let t = w("the electronic device may determine");
        let p = w("the electronlc device may determlne");
        assert_eq!(merge(&t, &p), None);
        // A formula read as other words.
        let t = w("82, 0.5%(061+062), or the like");
        let p = w("δ2, 0.5×(δ1+δ2), or the like");
        assert_eq!(
            merge(&t, &p).unwrap().join(" "),
            "δ2, 0.5×(δ1+δ2), or the like"
        );
    }
}
