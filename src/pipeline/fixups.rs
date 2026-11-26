//! Post-correction heuristics (ADR-0033): small, context-checked repairs of recurring
//! Tesseract misreads in patents, and the document evidence for keeping real hyphens at
//! line ends. Pure functions; each repair is narrow enough to be safe without a dictionary.

use crate::pipeline::ocr::PageText;
use std::collections::HashMap;

/// Repairs OCR misreads in place; returns how many words were changed.
/// - `¢)` / `(¢)` → `c)` / `(c)`: a claim or list step "c)" (a cent sign before a
///   parenthesis doesn't occur in patents).
/// - `™` closing a quotation opened by `“` on the same line → `”` (`“admask™` →
///   `“admask”`).
pub fn ocr(page: &mut PageText) -> usize {
    let mut changed = 0;
    for line in page.paragraphs.iter_mut().flat_map(|p| p.lines.iter_mut()) {
        let mut open = false;
        for w in &mut line.words {
            let mut text = match w.text.as_str() {
                "¢)" => "c)".to_string(),
                "(¢)" => "(c)".to_string(),
                t => t.to_string(),
            };
            let mut fixed = String::with_capacity(text.len());
            for c in text.chars() {
                match c {
                    '“' => open = true,
                    '”' => open = false,
                    '™' if open => {
                        open = false;
                        fixed.push('”');
                        continue;
                    }
                    _ => {}
                }
                fixed.push(c);
            }
            text = fixed;
            if text != w.text {
                w.text = text;
                changed += 1;
            }
        }
    }
    changed
}

/// How often each word is written inside a line in the document, lower-cased, without
/// surrounding punctuation; a line's last word is left out if it ends with a hyphen (a
/// line-end split such as `embodi-`). The evidence for `keep_hyphen`.
pub fn word_counts<'a>(lines: impl IntoIterator<Item = &'a str>) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        for (i, w) in words.iter().enumerate() {
            if i + 1 == words.len() && w.ends_with(['-', '–']) {
                continue;
            }
            let w = trim(w);
            if !w.is_empty() {
                *out.entry(w.to_lowercase()).or_default() += 1;
            }
        }
    }
    out
}

/// Whether the hyphen between `stem` (the line ends `stem-`) and `next` (the next line
/// starts with it) is real: the document writes `stem-next` inside a line more often than
/// `stemnext` (`discontiguously-arranged` 9 : 0 keeps it; EP's `knock-knock` 2 :
/// `knockknock` 20 doesn't).
pub fn keep_hyphen(counts: &HashMap<String, usize>, stem: &str, next: &str) -> bool {
    let (a, b) = (trim(stem).to_lowercase(), trim(next).to_lowercase());
    let n = |w: String| counts.get(&w).copied().unwrap_or(0);
    n(format!("{a}-{b}")) > n(format!("{a}{b}"))
}

/// A word without leading and trailing punctuation (quotes, brackets, commas).
fn trim(w: &str) -> &str {
    w.trim_matches(|c: char| !c.is_alphanumeric() && c != '-')
        .trim_end_matches('-')
        .trim_start_matches('-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Line, Paragraph, Word};

    fn page(lines: &[&[&str]]) -> PageText {
        let word = |t: &&str| Word {
            text: t.to_string(),
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
        };
        PageText {
            width: 1,
            height: 1,
            paragraphs: vec![Paragraph {
                lines: lines
                    .iter()
                    .map(|l| Line {
                        words: l.iter().map(word).collect(),
                    })
                    .collect(),
            }],
        }
    }

    fn texts(p: &PageText) -> Vec<Vec<String>> {
        p.paragraphs[0]
            .lines
            .iter()
            .map(|l| l.words.iter().map(|w| w.text.clone()).collect())
            .collect()
    }

    #[test]
    fn claim_steps_and_closing_quotes() {
        let mut p = page(&[
            &["¢)", "determining", "(¢)", "a", "¢"],
            &["an", "“admask™", "and", "a", "“tag", "mask™."],
            &["Brand™", "and", "“quoted”", "Mark™"],
        ]);
        assert_eq!(ocr(&mut p), 4);
        assert_eq!(
            texts(&p),
            [
                vec!["c)", "determining", "(c)", "a", "¢"],
                vec!["an", "“admask”", "and", "a", "“tag", "mask”."],
                vec!["Brand™", "and", "“quoted”", "Mark™"],
            ]
        );
    }

    #[test]
    fn hyphens_kept_only_with_evidence() {
        let c = word_counts([
            "within discontiguously-arranged cacheable space",
            "this “prior-art” method of embodi-",
            "a knockknock, knockknock or “knock-knock”",
        ]);
        assert!(keep_hyphen(&c, "discontiguously", "arranged,"));
        assert!(keep_hyphen(&c, "“prior", "Art"));
        assert!(!keep_hyphen(&c, "embodi", "ment"));
        assert!(!keep_hyphen(&c, "“knock", "knock”"));
        assert!(!c.contains_key("embodi"));
    }
}
