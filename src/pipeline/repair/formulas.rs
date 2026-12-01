//! Small-formula repairs of OCR'd text (owner): repairs of what OCR does to tiny
//! formula parts it can't read. Pure functions on words; each rule says what it recognises.
//!
//! - **Logarithm bases.** OCR turns the small subscript of `log₂(…)` into a stray `,` `;`
//!   `.` `:` or `z` (US5913228: `log,(256 MB/256 KB)=10`). The base after `log` is almost
//!   always 2, e or 10 (owner), so `log` + one stray mark + `(` is read as `log₂(`, `logₑ(`
//!   or `log₁₀(` by what OCR made of the mark.

/// The base a stray mark after `log` stands for, written as subscript.
fn log_base(mark: &str) -> Option<&'static str> {
    match mark {
        "," | ";" | "." | ":" | "2" | "z" | "Z" | "₂" => Some("₂"),
        "e" | "c" | "o" | "ₑ" => Some("ₑ"),
        "10" | "1o" | "lo" | "io" | "IO" | "1O" => Some("₁₀"),
        _ => None,
    }
}

/// A word `log` + stray mark + `(`…, with its base as subscript (`log,(4` → `log₂(4`), or
/// `None`. `next` is the following word: `log,` then `(4` is the split form, which returns
/// the joined `log₂(4` and `true` (the next word is used up).
pub fn log_word(word: &str, next: Option<&str>) -> Option<(String, bool)> {
    let rest = word
        .strip_prefix("log")
        .or_else(|| word.strip_prefix("Log"))?;
    let head = &word[..3];
    if let Some(i) = rest.find('(') {
        let base = log_base(&rest[..i])?;
        return Some((format!("{head}{base}{}", &rest[i..]), false));
    }
    let next = next?;
    if next.starts_with('(') {
        let base = log_base(rest)?;
        return Some((format!("{head}{base}{next}"), true));
    }
    None
}

/// Applies the small-formula fixes to a line's words, in place; how many words changed.
pub fn fix_words(words: &mut Vec<String>) -> usize {
    let mut changed = 0;
    let mut i = 0;
    while i < words.len() {
        let next = words.get(i + 1).cloned();
        if let Some((fixed, joined)) = log_word(&words[i], next.as_deref()) {
            words[i] = fixed;
            if joined {
                words.remove(i + 1);
            }
            changed += 1;
        }
        i += 1;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logarithm_bases() {
        assert_eq!(log_word("log,(4", None), Some(("log₂(4".into(), false)));
        assert_eq!(log_word("log;(x)", None), Some(("log₂(x)".into(), false)));
        assert_eq!(log_word("logz(n)", None), Some(("log₂(n)".into(), false)));
        assert_eq!(log_word("loge(x)", None), Some(("logₑ(x)".into(), false)));
        assert_eq!(log_word("log10(x)", None), Some(("log₁₀(x)".into(), false)));
        assert_eq!(
            log_word("log,", Some("(256")),
            Some(("log₂(256".into(), true))
        );
        // Not a logarithm with a lost base.
        assert_eq!(log_word("log(x)", None), None);
        assert_eq!(log_word("logs", None), None);
        assert_eq!(log_word("log,", Some("the")), None);
        assert_eq!(log_word("logic(x)", None), None);
        let mut w: Vec<String> = ["=", "log,", "(4", "GB/256", "KB)=14."]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(fix_words(&mut w), 1);
        assert_eq!(w, ["=", "log₂(4", "GB/256", "KB)=14."]);
    }
}
