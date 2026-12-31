//! An `a` that OCR joined to the word after it (`auser interface`): the page's ink shows the
//! space between them. Cut only where the joined form is no English word and the rest is one, so
//! `along` and `another` stay; `runtogether` cuts the others by the document's own words.

use super::vocabulary;
use crate::pipeline::ocr::{PageText, Word};
use image::GrayImage;
use std::collections::HashSet;

/// The least space after the `a`, as a share of the word's height (0.21 to 0.42 where a space is
/// printed, 0.05 to 0.15 inside a word), and against the widest space between its other letters.
const SPACE: f32 = 0.2;
const WIDER: f32 = 1.8;
/// And against the page's other words that start with an `a`.
const USUAL: f32 = 1.3;

/// Cuts the joined articles of an English page in two.
pub fn cut(image: &GrayImage, text: &mut PageText) {
    // How far the page's print may set an `a` from the letter after it (`and`, `are`): further
    // than nine in ten do.
    let mut usual: Vec<f32> = text
        .words()
        .filter(|w| candidate(&w.text).is_some_and(|rest| !joined(&w.text, rest)))
        .filter_map(|w| spaces(image, w))
        .map(|s| s.first)
        .collect();
    usual.sort_by(f32::total_cmp);
    let usual = usual.get(usual.len() * 9 / 10).copied().unwrap_or(0.0);
    let page: HashSet<String> = text.words().map(|w| w.text.to_lowercase()).collect();
    for l in text.lines_mut() {
        let mut i = 0;
        while i < l.words.len() {
            let w = &l.words[i];
            if let Some(rest) = candidate(&w.text)
                && joined(&w.text, rest)
                && (page.contains(rest) || !two_words(&w.text.to_lowercase(), rest))
                && let Some(s) = spaces(image, w)
                && s.first >= SPACE.max(WIDER * s.widest).max(USUAL * usual)
            {
                let mut article = w.clone();
                article.text.truncate(1);
                article.x1 = s.end;
                let word = &mut l.words[i];
                word.text.remove(0);
                word.x0 = s.next;
                l.words.insert(i, article);
            }
            i += 1;
        }
    }
}

/// The letters after a word's first `a`, if there are three or more, all small.
fn candidate(word: &str) -> Option<&str> {
    let rest = word.strip_prefix(['a', 'A'])?;
    let rest = rest.trim_end_matches(|c: char| !c.is_alphanumeric());
    (rest.len() >= 3 && rest.bytes().all(|b| b.is_ascii_lowercase())).then_some(rest)
}

/// Whether the word can only be an article and `rest`: before another vowel it would be `an`.
fn joined(word: &str, rest: &str) -> bool {
    !rest.starts_with(['a', 'e', 'i', 'o'])
        && vocabulary::english(rest)
        && !vocabulary::english(&word[..1 + rest.len()].to_lowercase())
}

/// Whether the letters may also be `at`, `as` or `an` and a word (`atits` for `at its`).
fn two_words(word: &str, rest: &str) -> bool {
    ["at", "as", "an"].iter().any(|w| word.starts_with(w)) && vocabulary::english(&rest[1..])
}

/// The blank columns inside a word's box, as shares of its height: after the first letter, the
/// widest of the others; and where that letter ends and the next begins.
struct Spaces {
    first: f32,
    widest: f32,
    end: f32,
    next: f32,
}

fn spaces(image: &GrayImage, w: &Word) -> Option<Spaces> {
    let (width, height) = image.dimensions();
    let (y0, y1) = (w.y0.max(0.0) as u32, (w.y1.max(0.0) as u32 + 1).min(height));
    let inked: Vec<u32> = (w.x0.max(0.0) as u32..(w.x1.max(0.0) as u32 + 1).min(width))
        .filter(|&x| (y0..y1).any(|y| image.get_pixel(x, y).0[0] < 128))
        .collect();
    let mut gaps = inked.windows(2).filter(|p| p[1] > p[0] + 1);
    let first = gaps.next()?;
    let size = |p: &[u32]| (p[1] - p[0] - 1) as f32 / (w.y1 - w.y0).max(1.0);
    Some(Spaces {
        first: size(first),
        widest: gaps.map(size).fold(0.0, f32::max),
        end: first[0] as f32,
        next: first[1] as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Line, Paragraph};
    use image::Luma;

    /// The words of a line whose letters are bars 10 pixels wide, 30 high, `space` after the
    /// first letter and 3 after the others.
    fn line(word: &str, space: u32) -> Vec<String> {
        let mut image = GrayImage::from_pixel(400, 60, Luma([255]));
        let mut x = 20;
        for i in 0..word.len() as u32 {
            for (dx, y) in (0..10).flat_map(|dx| (10..40).map(move |y| (dx, y))) {
                image.put_pixel(x + dx, y, Luma([0]));
            }
            x += 10 + if i == 0 { space } else { 3 };
        }
        let word = Word {
            text: word.into(),
            x0: 20.0,
            y0: 10.0,
            x1: x as f32,
            y1: 40.0,
            style: Default::default(),
        };
        let mut text = PageText {
            paragraphs: vec![Paragraph {
                lines: vec![Line { words: vec![word] }],
            }],
            ..Default::default()
        };
        cut(&image, &mut text);
        text.words().map(|w| w.text.clone()).collect()
    }

    #[test]
    fn joined_articles() {
        assert_eq!(line("auser", 9), ["a", "user"]);
        assert_eq!(line("Amethod,", 9), ["A", "method,"]);
        // No space printed; English as it stands; no English word after the `a`; `an` it would be.
        assert_eq!(line("auser", 3), ["auser"]);
        assert_eq!(line("along", 9), ["along"]);
        assert_eq!(line("atagmask", 9), ["atagmask"]);
        assert_eq!(line("aimage", 9), ["aimage"]);
        // `at its`.
        assert_eq!(line("atits", 9), ["atits"]);
    }
}
