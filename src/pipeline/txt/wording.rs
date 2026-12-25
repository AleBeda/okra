//! Lines joined into a paragraph's text, their words repaired on the evidence of the whole
//! document.

use super::hyphenates_compounds;
use crate::eval::dehyphenate_keeping;
use crate::pipeline::content::tables;
use crate::pipeline::lang::{Lang, latin_language};
use crate::pipeline::layout::digital::cjk;
use crate::pipeline::repair::{
    chemnames, fixups, groups, roman, runtogether, superscripts::chemistry_page,
};
use std::collections::HashMap;

/// How the document writes its words.
pub(super) struct Wording {
    /// Words written inside a line: a line-end hyphen is kept if the document writes the
    /// hyphenated form more often than the joined one (ADR-0033).
    counts: HashMap<String, usize>,
    /// Korean words written within lines: where a line ends inside a word or between two.
    hangul: fixups::HangulWords,
    /// Word pairs written side by side: the evidence for splitting words OCR ran together.
    pairs: HashMap<(String, String), usize>,
    /// The document reads as chemistry (`mi.` after a number is `ml.` there).
    chemistry: bool,
    /// How the document writes the R-group label R5 (`R⁵`), for `NHRS`.
    r5_form: Option<&'static str>,
    /// Compounds by their halves only where compounds are hyphenated (English, French).
    by_halves: bool,
}

impl Wording {
    /// From all the document's lines.
    pub fn of(lines: &[String]) -> Wording {
        let each = || lines.iter().map(String::as_str);
        let counts = fixups::word_counts(each());
        let sample = each().take(400).collect::<Vec<_>>().join(" ");
        Wording {
            hangul: fixups::hangul_words(each()),
            pairs: runtogether::pair_counts(each()),
            chemistry: chemistry_page(lines.iter().flat_map(|l| l.split_whitespace())),
            r5_form: groups::r5_form(&counts),
            by_halves: hyphenates_compounds(&sample),
            counts,
        }
    }

    /// A paragraph's lines as its text.
    pub fn paragraph(&self, lines: &[String]) -> String {
        // Per paragraph too: an English B1 has German and French claims.
        let text = join_lines(lines, &self.hangul);
        let by_halves = self.by_halves && hyphenates_compounds(&text);
        let text = self.dehyphenated(&text, by_halves);
        let english = latin_language(&text) == Some(Lang::Eng);
        let mut text = runtogether::repair(&text, &self.counts, &self.pairs, english);
        // Misread letters in chemical names (and, in English, `i` for `l` in words).
        // `OKRA_NO_CHEMNAMES`: off, for measuring its cost (ADR-0119).
        if std::env::var_os("OKRA_NO_CHEMNAMES").is_none() {
            text = chemnames::repair(&text, english.then_some(&self.counts), self.chemistry);
        }
        // Roman numerals of formula numbers and the like (`formula Vil`, `Chapter Il`).
        text = roman::repair(&text);
        // Formula leftovers in chemistry (`NHRS`, `NSO,R3`, `—A—-B`).
        if self.chemistry {
            text = groups::repair(&text, self.r5_form);
        }
        one_spaced(&text)
    }

    /// A footnote's lines as its text: joined only.
    pub fn footnote(&self, lines: &[String]) -> String {
        one_spaced(&self.dehyphenated(&join_lines(lines, &self.hangul), self.by_halves))
    }

    fn dehyphenated(&self, text: &str, by_halves: bool) -> String {
        dehyphenate_keeping(text, |stem, next| {
            fixups::keep_hyphen(&self.counts, stem, next, by_halves)
        })
    }

    /// A table with the words hyphenated inside its cells joined.
    pub fn table(&self, t: &tables::Table) -> tables::Table {
        unhyphen_cells(t, &self.counts, self.by_halves)
    }
}

fn one_spaced(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Joins a paragraph's lines with line breaks, except between two CJK characters, which
/// are written without a space (Chinese and Japanese don't separate words); between two
/// Hangul syllables, Korean words being separated by spaces, as the document's own words
/// (`hangul`, `fixups::hangul_space`) say.
fn join_lines(lines: &[String], hangul: &fixups::HangulWords) -> String {
    let mut out = String::new();
    for l in lines {
        let cjk_break = out.chars().last().is_some_and(cjk)
            && l.chars().next().is_some_and(cjk)
            && !(out
                .chars()
                .last()
                .is_some_and(|c| ('\u{AC00}'..='\u{D7AF}').contains(&c))
                && fixups::hangul_space(
                    out.split_whitespace().last().unwrap_or(""),
                    l.split_whitespace().next().unwrap_or(""),
                    hangul,
                ));
        if !out.is_empty() && !cjk_break {
            out.push('\n');
        }
        out += l;
    }
    out
}

/// A table's cells with the words hyphenated at a line end inside a cell joined (`clas-
/// sification` → `classification`), as in running text (`fixups::keep_hyphen`: a hyphen the
/// document writes inside lines stays, `time-varying`); not before a conjunction (`pre- and
/// post-treatment`).
fn unhyphen_cells(
    t: &tables::Table,
    counts: &std::collections::HashMap<String, usize>,
    by_halves: bool,
) -> tables::Table {
    const CONJUNCTIONS: [&str; 8] = ["and", "or", "und", "oder", "bis", "et", "ou", "to"];
    let fix = |cell: &String| -> String {
        let words: Vec<&str> = cell.split(' ').collect();
        let mut out = String::new();
        let mut i = 0;
        while i < words.len() {
            let w = words[i];
            let next = words.get(i + 1).copied().unwrap_or("");
            let stem = w.strip_suffix('-').unwrap_or("");
            let split = stem.chars().last().is_some_and(char::is_alphabetic)
                && next.chars().next().is_some_and(char::is_lowercase)
                && !CONJUNCTIONS.contains(&next);
            if !out.is_empty() {
                out.push(' ');
            }
            if split {
                // In an address the hyphen is the address's own (`www.brenda- enzymes.org`).
                let address = stem.contains(['.', '/', '@']) || next.contains(['/', '@']);
                let keep = address || fixups::keep_hyphen(counts, stem, next, by_halves);
                out.push_str(stem);
                if keep {
                    out.push('-');
                }
                out.push_str(next);
                i += 2;
            } else {
                out.push_str(w);
                i += 1;
            }
        }
        out
    };
    tables::Table {
        rows: t.rows.iter().map(|r| r.iter().map(fix).collect()).collect(),
        ..t.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_hyphenated_inside_cells_join() {
        let t = tables::Table {
            bbox: [0.0; 4],
            rows: vec![vec![
                "clas- sification".to_string(),
                "time- varying signal".into(),
                "pre- and post-treatment".into(),
                "www.brenda- enzymes.org".into(),
            ]],
            from_image: false,
            spans: vec![vec![1, 1, 1, 1]],
        };
        let counts: std::collections::HashMap<String, usize> =
            [("time-varying".to_string(), 3)].into_iter().collect();
        let fixed = unhyphen_cells(&t, &counts, true);
        assert_eq!(
            fixed.rows[0],
            [
                "classification",
                "time-varying signal",
                "pre- and post-treatment",
                "www.brenda-enzymes.org"
            ]
        );
    }
}
