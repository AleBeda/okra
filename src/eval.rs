//! OCR quality metrics, used by the benchmark (Phase 1) and the regression harness.
//!
//! All metrics compare a reference text (ground truth) with a hypothesis (OCR output).

use std::collections::HashMap;

/// Collapse every run of whitespace into a single space and trim.
pub fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Join words hyphenated at line ends ("Ausfüh-\nrungsform" → "Ausführungsform"), so texts
/// with different line breaks compare equal. The hyphen is dropped only when the next line
/// starts lowercase; before an uppercase letter it is a real hyphen and is kept, without
/// the line break ("Broadcast-\nTerrestrial" → "Broadcast-Terrestrial", "Wi-\nFi" → "Wi-Fi").
pub fn dehyphenate(text: &str) -> String {
    dehyphenate_keeping(text, |_, _| false)
}

/// `dehyphenate`, except that a hyphen before a lowercase line start is also kept (without
/// the line break) when `keep(stem, next)` says it is real; `stem` is the last word before
/// the hyphen, `next` the first word of the next line.
pub fn dehyphenate_keeping(text: &str, keep: impl Fn(&str, &str) -> bool) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::with_capacity(text.len());
    let mut carry = String::new();
    for (i, line) in lines.iter().enumerate() {
        carry.push_str(if carry.is_empty() {
            line
        } else {
            line.trim_start()
        });
        let next = lines.get(i + 1).and_then(|n| n.trim_start().chars().next());
        let trimmed = carry.trim_end();
        if let Some(stem) = trimmed.strip_suffix(['-', '–'])
            && stem.chars().last().is_some_and(char::is_alphabetic)
            && let Some(next) = next
        {
            if next.is_lowercase() {
                let last = stem.split_whitespace().last().unwrap_or(stem);
                let first = lines[i + 1].split_whitespace().next().unwrap_or("");
                let len = if keep(last, first) {
                    trimmed.len()
                } else {
                    stem.len()
                };
                carry.truncate(len);
                continue;
            }
            if next.is_uppercase() && trimmed.ends_with('-') {
                carry.truncate(trimmed.len());
                continue;
            }
        }
        out.push_str(&carry);
        out.push('\n');
        carry.clear();
    }
    out
}

/// Map typographic quotes to ASCII (`“”„‟` → `"`, `‘’‚‛` → `'`), so quote style
/// differences between engines and references don't count as errors.
pub fn fold_quotes(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '“' | '”' | '„' | '‟' => '"',
            '‘' | '’' | '‚' | '‛' => '\'',
            c => c,
        })
        .collect()
}

/// Map full-width ASCII forms (`０-９`, `Ａ-Ｚ`, `［`) and Roman numeral characters (`Ⅰ`, `Ⅴ`)
/// to ASCII, so a recognizer writing `0004` for a printed `０００４` doesn't count as an
/// error (OCR can't tell the widths apart reliably).
pub fn fold_width(text: &str) -> String {
    const ROMAN: [&str; 16] = [
        "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "L", "C", "D",
        "M",
    ];
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c as u32 {
            0xFF01..=0xFF5E => out.push(char::from_u32(c as u32 - 0xFF01 + 0x21).unwrap()),
            0x3000 => out.push(' '),
            n @ 0x2160..=0x216F => out.push_str(ROMAN[(n - 0x2160) as usize]),
            n @ 0x2170..=0x217F => out.push_str(&ROMAN[(n - 0x2170) as usize].to_lowercase()),
            _ => out.push(c),
        }
    }
    out
}

/// Remove all whitespace (for CJK text, where spacing in OCR output is arbitrary).
pub fn strip_whitespace(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Character error rate: Levenshtein distance over chars divided by the reference length.
/// Order-sensitive, so it also penalizes wrong column order.
pub fn cer(reference: &str, hypothesis: &str) -> f64 {
    let n = reference.chars().count();
    if n == 0 {
        return if hypothesis.is_empty() { 0.0 } else { 1.0 };
    }
    levenshtein(reference, hypothesis) as f64 / n as f64
}

/// Levenshtein distance over chars.
pub fn levenshtein(reference: &str, hypothesis: &str) -> usize {
    let r: Vec<char> = reference.chars().collect();
    let h: Vec<char> = hypothesis.chars().collect();
    let mut prev: Vec<usize> = (0..=h.len()).collect();
    let mut cur = vec![0; h.len() + 1];
    for (i, rc) in r.iter().enumerate() {
        cur[0] = i + 1;
        for (j, hc) in h.iter().enumerate() {
            let sub = prev[j] + usize::from(rc != hc);
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[h.len()]
}

/// Precision, recall and F1 over token multisets. Order-insensitive, so it measures
/// recognition quality independently of reading order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prf {
    pub precision: f64,
    pub recall: f64,
    pub f1: f64,
}

pub fn bag_prf<'a>(
    reference: impl IntoIterator<Item = &'a str>,
    hypothesis: impl IntoIterator<Item = &'a str>,
) -> Prf {
    let mut counts: HashMap<&str, i64> = HashMap::new();
    let mut n_ref = 0;
    for t in reference {
        *counts.entry(t).or_default() += 1;
        n_ref += 1;
    }
    let (mut n_hyp, mut matched) = (0, 0);
    for t in hypothesis {
        n_hyp += 1;
        if let Some(c) = counts.get_mut(t)
            && *c > 0
        {
            *c -= 1;
            matched += 1;
        }
    }
    let ratio = |a: i64, b: i64| if b == 0 { 0.0 } else { a as f64 / b as f64 };
    let (precision, recall) = (ratio(matched, n_hyp), ratio(matched, n_ref));
    let f1 = if precision + recall == 0.0 {
        0.0
    } else {
        2.0 * precision * recall / (precision + recall)
    };
    Prf {
        precision,
        recall,
        f1,
    }
}

/// Word-level bag P/R/F1 (whitespace tokens). For Latin scripts.
pub fn word_prf(reference: &str, hypothesis: &str) -> Prf {
    bag_prf(reference.split_whitespace(), hypothesis.split_whitespace())
}

/// Character-level bag P/R/F1 ignoring whitespace. For CJK scripts.
pub fn char_prf(reference: &str, hypothesis: &str) -> Prf {
    let r: Vec<String> = strip_whitespace(reference)
        .chars()
        .map(String::from)
        .collect();
    let h: Vec<String> = strip_whitespace(hypothesis)
        .chars()
        .map(String::from)
        .collect();
    bag_prf(r.iter().map(String::as_str), h.iter().map(String::as_str))
}

/// Word n-gram bag P/R/F1. Order-sensitive at short range: mixed-up columns, merged
/// lines and broken paragraph joins create n-grams the reference doesn't have.
pub fn ngram_prf(reference: &str, hypothesis: &str, n: usize) -> Prf {
    let grams = |t: &str| -> Vec<String> {
        let w: Vec<&str> = t.split_whitespace().collect();
        w.windows(n).map(|g| g.join(" ")).collect()
    };
    let (r, h) = (grams(reference), grams(hypothesis));
    bag_prf(r.iter().map(String::as_str), h.iter().map(String::as_str))
}

/// Tokens that look like line numbers: multiples of 5 from 5 to 70, standing alone.
pub fn line_number_tokens(text: &str) -> usize {
    text.split_whitespace()
        .filter_map(|t| t.parse::<u32>().ok().filter(|_| !t.starts_with('0')))
        .filter(|n| (5..=70).contains(n) && n % 5 == 0)
        .count()
}

/// Paragraph numbers at the start of a line, and those elsewhere in a line. In a text
/// with one paragraph per line (the `.txt`), the second count measures merged paragraphs.
pub fn paragraph_number_placement(text: &str) -> (usize, usize) {
    let mut start = 0;
    let mut total = 0;
    for line in text.lines() {
        let nums = paragraph_numbers(line);
        total += nums.len();
        if nums
            .first()
            .is_some_and(|n| line.trim_start().starts_with(n))
        {
            start += 1;
        }
    }
    (start, total - start)
}

/// Paragraph numbers such as `[0012]` or `[48]` (1–5 digits in square brackets), in order.
pub fn paragraph_numbers(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            let digits = bytes[i + 1..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
            let close = i + 1 + digits;
            if (1..=5).contains(&digits) && bytes.get(close) == Some(&b']') {
                out.push(&text[i..=close]);
                i = close + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Bag P/R/F1 of paragraph numbers.
pub fn paragraph_number_prf(reference: &str, hypothesis: &str) -> Prf {
    bag_prf(paragraph_numbers(reference), paragraph_numbers(hypothesis))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cer_basics() {
        assert_eq!(cer("abc", "abc"), 0.0);
        assert_eq!(cer("abcd", "abxd"), 0.25);
        assert_eq!(cer("ab", ""), 1.0);
        assert_eq!(cer("", ""), 0.0);
        assert!((cer("kitten", "sitting") - 3.0 / 6.0).abs() < 1e-9);
    }

    #[test]
    fn word_prf_ignores_order_and_counts_duplicates() {
        let p = word_prf("a b a c", "c a b a");
        assert_eq!(p.f1, 1.0);
        let p = word_prf("a a b", "a b x");
        assert!((p.precision - 2.0 / 3.0).abs() < 1e-9);
        assert!((p.recall - 2.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn char_prf_ignores_whitespace() {
        assert_eq!(char_prf("权利 要求", "权 利要求").f1, 1.0);
    }

    #[test]
    fn paragraph_numbers_found() {
        let t = "[0012] foo [48] bar [123456] baz [a1] [] [00001]";
        assert_eq!(paragraph_numbers(t), vec!["[0012]", "[48]", "[00001]"]);
    }

    #[test]
    fn dehyphenate_joins_line_end_hyphens() {
        assert_eq!(
            dehyphenate("Ausfüh-\nrungs-\nform ok\nWi-\nFi\nBroadcast-\nTerrestrial\n"),
            "Ausführungsform ok\nWi-Fi\nBroadcast-Terrestrial\n"
        );
        assert_eq!(dehyphenate("a 5-\n10 b"), "a 5-\n10 b\n");
    }

    #[test]
    fn ngrams_are_order_sensitive() {
        assert_eq!(ngram_prf("a b c d", "a b c d", 2).f1, 1.0);
        assert_eq!(ngram_prf("a b c d", "c d a b", 2).precision, 2.0 / 3.0);
    }

    #[test]
    fn line_numbers_and_placement() {
        assert_eq!(line_number_tokens("unit 15 5 75 05 12 70"), 3);
        assert_eq!(
            paragraph_number_placement("[0012] a [1] b [0013] c\nx [0014] y\n"),
            (1, 3)
        );
    }

    #[test]
    fn fold_width_maps_to_ascii() {
        assert_eq!(fold_width("【０００４】ＩＩ Ⅴ ｍ"), "【0004】II V m");
    }

    #[test]
    fn fold_quotes_maps_to_ascii() {
        assert_eq!(fold_quotes("„a“ ‘b’"), "\"a\" 'b'");
    }

    #[test]
    fn normalize_collapses_whitespace() {
        assert_eq!(normalize("  a \n\t b  "), "a b");
    }
}
