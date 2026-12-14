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
use crate::pipeline::ocr::{Line, Word};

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

/// A line's mean word confidence below this (weighted by characters) is read again on its own
/// (the line-level re-read, `accurate`): a scratch or a blotch over a few lines of a page
/// that otherwise reads well.
pub const WEAK_LINE: f32 = 60.0;

/// The lines of a page to read again on their own: three words or more, Tesseract's
/// confidence known and below `WEAK_LINE`. (paragraph, line) indices.
pub fn weak_lines(text: &PageText) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (pi, p) in text.paragraphs.iter().enumerate() {
        for (li, l) in p.lines.iter().enumerate() {
            if l.words.len() < 3 {
                continue;
            }
            let (mut sum, mut n) = (0.0f32, 0usize);
            for w in &l.words {
                let Some(c) = w.style.conf else { continue };
                let k = w.text.chars().count();
                sum += c * k as f32;
                n += k;
            }
            if n > 0 && sum / (n as f32) < WEAK_LINE {
                out.push((pi, li));
            }
        }
    }
    out
}

/// The share of a line's characters in plausible tokens (0–1).
pub fn line_plausibility(tokens: &[&str]) -> f32 {
    let all: usize = tokens.iter().map(|t| t.chars().count()).sum();
    let good: usize = tokens
        .iter()
        .filter(|t| plausible(t))
        .map(|t| t.chars().count())
        .sum();
    if all == 0 {
        0.0
    } else {
        good as f32 / all as f32
    }
}

/// A line read again (`read`, a line recogniser's text for the line's box) in place of
/// Tesseract's, when it is clearly more plausible (a tenth of its characters more in
/// plausible tokens) and about as long (a recogniser that lost half the line is no better):
/// its words spread over the line's width by their characters, so the PDF's text layer still
/// lies over the scan.
pub fn better_line(old: &Line, read: &str) -> Option<Line> {
    let tokens: Vec<&str> = read.split_whitespace().collect();
    let old_tokens: Vec<&str> = old.words.iter().map(|w| w.text.as_str()).collect();
    let chars = |ts: &[&str]| ts.iter().map(|t| t.chars().count()).sum::<usize>();
    let (n_new, n_old) = (chars(&tokens), chars(&old_tokens));
    if tokens.is_empty() || 2 * n_new < n_old || n_new > 2 * n_old {
        return None;
    }
    if line_plausibility(&tokens) < line_plausibility(&old_tokens) + 0.1 {
        return None;
    }
    let (first, last) = (old.words.first()?, old.words.last()?);
    let (x0, x1) = (first.x0, last.x1);
    let y0 = old.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
    let y1 = old.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
    // Each word's share of the width: its characters, and one for the space after it.
    let units = (n_new + tokens.len() - 1) as f32;
    let step = (x1 - x0) / units;
    let mut x = x0;
    let words = tokens
        .iter()
        .map(|t| {
            let w = t.chars().count() as f32 * step;
            let word = Word {
                text: t.to_string(),
                x0: x,
                y0,
                x1: x + w,
                y1,
                style: Default::default(),
            };
            x += w + step;
            word
        })
        .collect();
    Some(Line { words })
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

    #[test]
    fn weak_lines_read_again() {
        let word = |t: &str, x: f32, conf: f32| Word {
            text: t.into(),
            x0: x,
            y0: 0.0,
            x1: x + 10.0 * t.len() as f32,
            y1: 20.0,
            style: crate::pipeline::ocr::Style {
                conf: Some(conf),
                ..Default::default()
            },
        };
        let weak = Line {
            words: vec![
                word("Tbe", 0.0, 30.0),
                word("'.,:", 40.0, 20.0),
                word("dcvice", 90.0, 40.0),
            ],
        };
        let good = Line {
            words: vec![
                word("The", 0.0, 95.0),
                word("new", 40.0, 96.0),
                word("device", 90.0, 93.0),
            ],
        };
        let page = PageText {
            confidence: None,
            width: 200,
            height: 100,
            paragraphs: vec![Paragraph {
                lines: vec![good.clone(), weak.clone()],
            }],
        };
        assert_eq!(weak_lines(&page), [(0, 1)]);
        let better = better_line(&weak, "The new device").unwrap();
        let texts: Vec<&str> = better.words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, ["The", "new", "device"]);
        assert_eq!(better.words[0].x0, 0.0);
        assert!((better.words[2].x1 - weak.words[2].x1).abs() < 0.01);
        // Not when it lost half the line, nor when it is no more plausible.
        assert!(better_line(&weak, "The").is_none());
        assert!(better_line(&good, "The new device").is_none());
    }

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
