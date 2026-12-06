//! A second reading of badly read Latin-script scans with PaddleOCR (`--preset accurate`;
//! owner, 2026-12-06). Tesseract collapses on damaged scans (dust and scratches, heavy
//! noise, 75 dpi) where PaddleOCR still reads them; on clean pages Tesseract is as good or
//! slightly better and twice as fast. So a page Tesseract read with low confidence is read
//! again by PaddleOCR, and the reading that looks more like text is kept.
//!
//! Calibrated on the degradation series (English, German, French; 20 variants each, word F1
//! known): below a mean confidence of about 86 PaddleOCR wins nearly always, clean pages
//! score 91–93. Keeping PaddleOCR's reading only when it is at least as plausible as
//! Tesseract's never did worse than Tesseract alone (mean F1 0.740 → 0.882 over the
//! series; a perfect choice: 0.907). Pure functions.

use super::PageText;

/// Below this mean word confidence (0–100) a page is read again.
pub const CONFIDENCE: f32 = 88.0;

/// A page whose text is less plausible than this is read again even if it passes for no
/// text page: noise reduced it to garbage (the degradation series' noise at 150 and 120 dpi;
/// drawing sheets' labels are plausible).
pub const GARBAGE: f32 = 0.5;

/// Whether Tesseract's reading of a page is doubtful enough to read it again: low
/// confidence on a text page, or on a page whose text is mostly garbage. A drawing sheet's
/// scattered labels always read with low confidence but look like text (`102`, `FIG. 3`;
/// US 4 041 467: 117 drawing sheets among its 122 low-confidence pages); a text page
/// destroyed by noise reads as short garbage that passes for no text page.
pub fn needed(text: &PageText) -> bool {
    text.confidence.is_some_and(|c| c.mean < CONFIDENCE)
        && (text_page(text) || plausibility(text) < GARBAGE)
}

/// The layout's text-page rule (`layout::TEXT_LINES` lines of `TEXT_LINE_CHARS` characters),
/// counted on the OCR's lines without the layout analysis (which took 0.2 s a page on
/// drawing sheets).
fn text_page(text: &PageText) -> bool {
    use crate::pipeline::layout::{TEXT_LINE_CHARS, TEXT_LINES};
    text.paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .filter(|l| {
            l.words
                .iter()
                .map(|w| w.text.chars().count())
                .sum::<usize>()
                >= TEXT_LINE_CHARS
        })
        .count()
        >= TEXT_LINES
}

/// Single characters that are words or ordinary marks.
const SINGLE: &[&str] = &[
    "a", "A", "I", "à", "y", "o", "e", "u", "O", "E", "À", "&", "-", "–", "—", "=", "+",
];

/// Whether a token looks like text: a word of letters (all lower case, all capitals or
/// capitalised; apostrophes and hyphens inside), possibly in brackets or quotes and followed
/// by punctuation; a number; a paragraph label; or a single ordinary character. OCR garbage
/// (`'.,:`, `iI1l`, `eLectrode`) is not.
pub fn plausible(token: &str) -> bool {
    if SINGLE.contains(&token) {
        return true;
    }
    let lead = |c: char| "([\"'«„“".contains(c);
    let trail = |c: char| ")]\"'»“”.,;:!?".contains(c);
    let core = token.trim_start_matches(lead).trim_end_matches(trail);
    if core.is_empty() {
        return false;
    }
    // A number (`5,565,658`, `1.5`, `30%`, `12°`) or a label (`[0014]`, `(12)`, `12.`).
    let digits = core
        .trim_start_matches(['[', '(', '【'])
        .trim_end_matches([']', ')', '】']);
    if digits.starts_with(|c: char| c.is_ascii_digit())
        && digits
            .chars()
            .all(|c| c.is_ascii_digit() || ".,/-–%°".contains(c))
    {
        return true;
    }
    // A word: letters, with apostrophes and hyphens only between letters.
    let parts: Vec<&str> = core.split(['\'', '’', '-']).collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || !p.chars().all(char::is_alphabetic))
    {
        return false;
    }
    let letters: String = parts.concat();
    if letters.chars().count() == 1 {
        return SINGLE.contains(&letters.as_str());
    }
    let mut chars = letters.chars();
    let first = chars.next().unwrap();
    let rest: String = chars.collect();
    letters.chars().all(char::is_lowercase)
        || letters.chars().all(char::is_uppercase)
        || (first.is_uppercase() && rest.chars().all(char::is_lowercase))
}

/// The share of a reading's characters in plausible tokens (0–1).
pub fn plausibility(text: &PageText) -> f32 {
    let (mut good, mut all) = (0usize, 0usize);
    for w in text
        .paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|l| &l.words)
    {
        let n = w.text.chars().count();
        all += n;
        if plausible(&w.text) {
            good += n;
        }
    }
    if all == 0 {
        0.0
    } else {
        good as f32 / all as f32
    }
}

/// Whether the second reading is kept: it has text and is at least as plausible.
pub fn prefer_second(first: &PageText, second: &PageText) -> bool {
    let words = |t: &PageText| {
        t.paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .count()
    };
    words(second) > 0 && plausibility(second) >= plausibility(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Line, Paragraph, Word};

    fn conf(mean: f32) -> crate::pipeline::ocr::Confidence {
        crate::pipeline::ocr::Confidence { mean, low: mean }
    }

    fn page(words: &[&str], confidence: Option<crate::pipeline::ocr::Confidence>) -> PageText {
        PageText {
            width: 100,
            height: 100,
            paragraphs: vec![Paragraph {
                lines: vec![Line {
                    words: words
                        .iter()
                        .map(|t| Word {
                            text: t.to_string(),
                            x0: 0.0,
                            y0: 0.0,
                            x1: 1.0,
                            y1: 1.0,
                            style: Default::default(),
                        })
                        .collect(),
                }],
            }],
            confidence,
        }
    }

    #[test]
    fn plausible_tokens() {
        for t in [
            "electrode",
            "Electrode",
            "ELECTRODE",
            "signal-to-noise",
            "l'invention",
            "[0014]",
            "5,565,658",
            "(12)",
            "Gerpheide,",
            "a",
            "I",
            "«durée»",
            "Straße.",
            "12.",
        ] {
            assert!(plausible(t), "{t}");
        }
        for t in [
            "'.,:",
            "iI1l",
            "eLectrode",
            "x",
            "~",
            "co1umn",
            "e-",
            "Pate[0014]",
        ] {
            assert!(!plausible(t), "{t}");
        }
    }

    #[test]
    fn a_doubtful_page_is_read_again_and_the_better_reading_kept() {
        assert!(needed(&page(&["x"], Some(conf(54.0)))));
        assert!(!needed(&page(&["x"], Some(conf(92.0)))));
        assert!(!needed(&page(&["x"], None)));
        let tesseract = page(
            &["In", "U.S.", "Pate'.", "iI1l", "electr0des"],
            Some(conf(54.0)),
        );
        let paddle = page(&["In", "U.S.", "Patent", "Nos.", "electrodes"], None);
        assert!(prefer_second(&tesseract, &paddle));
        assert!(!prefer_second(&paddle, &tesseract));
        assert!(!prefer_second(&tesseract, &page(&[], None)));
    }
}
