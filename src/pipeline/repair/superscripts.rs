//! Superscripts of R-group labels in chemistry text (PLAN item 12): Markush definitions
//! name their groups `R¹` … `R¹⁰`, `Q¹`, `Q²`, and Tesseract turns the small raised digit
//! into a mark on the line: `R¹` → `R’`, `R'`, `R%`, `R®`, `R?`, `R!`. The same marks stand
//! for different digits, and `R’` is also a real prime (`R′`), so the text can't be
//! repaired: as for subscripts (`repair::subscripts`), the raised small glyphs of a
//! candidate word are found in the image (`raised_groups`), each read alone as a digit, and
//! put back where OCR left the mark (`rewrite`). A prime is not read as a sure digit, so a
//! word with a prime stays as OCR read it; so does any word in doubt.
//! Only on pages that read as chemistry (`chemistry_page`): elsewhere `R’` or `R2` are
//! resistors and references.

use super::subscripts::{Glyph, components};
use image::GrayImage;

/// What OCR makes of a raised digit after a group letter (also `Y` for `¹`, but only after
/// a free-standing letter or another label: `RY,` is `R¹,`, `R°RY®` is `R⁹R¹⁰`, `MEMORY` and
/// `CARRY` are words).
const MARKS: &[char] = &[
    '\'', '’', '‘', '"', '”', '“', '%', '®', '?', '!', '*', '°', '™', '¢', 'Y', '0', '1', '2', '3',
    '4', '5', '6', '7', '8', '9',
];

/// Group letters of Markush definitions.
const GROUPS: &[char] = &['R', 'Q'];

/// Words that mark a page as chemistry (Markush definitions use them around every group).
const CHEMISTRY: &[&str] = &[
    "alkyl",
    "aryl",
    "alkoxy",
    "alkylene",
    "heteroaryl",
    "heterocyclyl",
    "cycloalkyl",
    "halo",
    "haloalkyl",
];

/// A page that reads as chemistry: at least three chemistry words (`alkyl`, `aryl` …), or
/// at least four group labels with a mark (`R’`, `R%`, `Q?`: a list of Markush groups;
/// full-size `R1`, `R2` are resistors and don't count).
pub fn chemistry_page<'a>(words: impl Iterator<Item = &'a str>) -> bool {
    let (mut chem, mut labels) = (0, 0);
    for w in words {
        let plain = w.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase();
        chem += usize::from(CHEMISTRY.contains(&plain.as_str()));
        let c: Vec<char> = w.chars().collect();
        labels += usize::from(slots(&c).iter().any(|&(s, _)| !c[s].is_ascii_digit()));
    }
    chem >= 3 || labels >= 4
}

/// The marks after each group letter of `word`: (start, end) in chars, at most two marks
/// (`R!°` is `R¹⁰`). A group letter follows a capital, `(`, `)`, `-`, another label
/// (`NR⁶R⁷`) or the word's start, never a small letter (`aR`); a mark run never takes the
/// word's final punctuation.
fn slots(c: &[char]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let after_slot = out.last().is_some_and(|&(_, e)| e == i);
        let starts = GROUPS.contains(&c[i])
            && (i == 0
                || after_slot
                || c[i - 1].is_ascii_uppercase()
                || "()-—–".contains(c[i - 1]));
        let free = i == 0 || after_slot || "()-—–".contains(c[i - 1]);
        let mark = |ch: char| MARKS.contains(&ch) && (ch != 'Y' || free);
        if starts && i + 1 < c.len() && mark(c[i + 1]) {
            let mut e = i + 2;
            if e < c.len() && MARKS.contains(&c[e]) && c[e] != 'Y' {
                e += 1;
            }
            out.push((i + 1, e));
            i = e;
        } else {
            i += 1;
        }
    }
    out
}

/// A word that may hold a group label with a garbled superscript: `R’,`, `R%`, `NR®R’`,
/// `-C(O)R?`, `(Q%),`, `R6`.
pub fn candidate(word: &str) -> bool {
    let c: Vec<char> = word.chars().collect();
    !slots(&c).is_empty()
}

/// The word image's raised small glyphs, left to right, grouped into numbers (`R¹⁰`). A
/// superscript is clearly shorter than the capitals, starts at their top and ends well above
/// their baseline (a comma or a subscript ends on or below it).
pub fn raised_groups(word: &GrayImage) -> Vec<Vec<Glyph>> {
    let boxes = components(word);
    let tallest = boxes.iter().map(|b| b.3 - b.1).max().unwrap_or(0);
    let tall: Vec<&Glyph> = boxes
        .iter()
        .filter(|b| (b.3 - b.1) * 10 >= tallest * 9)
        .collect();
    let (Some(top), Some(base)) = (
        tall.iter().map(|b| b.1).min(),
        tall.iter().map(|b| b.3).max(),
    ) else {
        return Vec::new();
    };
    let cap = (base - top).max(1) as f32;
    let mut groups: Vec<Vec<Glyph>> = Vec::new();
    for b in boxes {
        let gh = (b.3 - b.1) as f32;
        let raised =
            (b.1 as f32) < top as f32 + 0.15 * cap && (b.3 as f32) < base as f32 - 0.3 * cap;
        // Superscript digits measure about half a capital; a prime or a degree sign less.
        if gh < 0.4 * cap || gh > 0.75 * cap || !raised {
            continue;
        }
        match groups.last_mut() {
            Some(g) if (b.0 as f32) < g.last().unwrap().2 as f32 + 0.25 * cap => g.push(b),
            _ => groups.push(vec![b]),
        }
    }
    groups
}

/// `word` with the superscript numbers (left to right) put where OCR left marks after a
/// group letter (`R%,` + [5] → `R⁵,`). Numbers and mark runs must match one to one;
/// otherwise `None`.
pub fn rewrite(word: &str, numbers: &[String]) -> Option<String> {
    let c: Vec<char> = word.chars().collect();
    let slots = slots(&c);
    if slots.is_empty() || slots.len() != numbers.len() {
        return None;
    }
    let mut out = String::new();
    let mut at = 0;
    for (&(s, e), n) in slots.iter().zip(numbers) {
        out.extend(&c[at..s]);
        out.extend(n.chars().map(superscript));
        at = e;
    }
    out.extend(&c[at..]);
    (out != word).then_some(out)
}

fn superscript(d: char) -> char {
    match d {
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        _ => char::from_u32('⁰' as u32 + d.to_digit(10).unwrap_or(0)).unwrap_or(d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    fn n(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn group_labels_with_marks_are_candidates() {
        for w in [
            "R’,",
            "R%,",
            "R®",
            "NR®R’,",
            "-C(O)R?",
            "(Q%),",
            "R6,",
            "R®is",
            "R!°,",
        ] {
            assert!(candidate(w), "{w}");
        }
        for w in [
            "R,", "Rule", "R", "QR", "aR’", "Ra", "RAF1", "MEMORY", "CARRY",
        ] {
            assert!(!candidate(w), "{w}");
        }
    }

    #[test]
    fn digits_go_where_ocr_left_marks() {
        assert_eq!(rewrite("R%,", &n(&["5"])).as_deref(), Some("R⁵,"));
        assert_eq!(rewrite("R’,", &n(&["2"])).as_deref(), Some("R²,"));
        assert_eq!(rewrite("R®is", &n(&["8"])).as_deref(), Some("R⁸is"));
        assert_eq!(
            rewrite("NR®R’,", &n(&["6", "7"])).as_deref(),
            Some("NR⁶R⁷,")
        );
        assert_eq!(rewrite("R!°,", &n(&["10"])).as_deref(), Some("R¹⁰,"));
        assert_eq!(rewrite("-C(O)R?", &n(&["9"])).as_deref(), Some("-C(O)R⁹"));
        assert_eq!(rewrite("(Q%),", &n(&["2"])).as_deref(), Some("(Q²),"));
        assert_eq!(rewrite("R6,", &n(&["6"])).as_deref(), Some("R⁶,"));
        assert_eq!(rewrite("R3", &n(&["3"])).as_deref(), Some("R³"));
        assert_eq!(
            rewrite("R°RY®,", &n(&["9", "10"])).as_deref(),
            Some("R⁹R¹⁰,")
        );
    }

    #[test]
    fn a_mismatch_leaves_the_word() {
        assert_eq!(rewrite("NR®R’,", &n(&["6"])), None);
        assert_eq!(rewrite("R’,", &n(&[])), None);
        assert_eq!(rewrite("R,", &n(&["1"])), None);
    }

    #[test]
    fn chemistry_pages_have_chemistry_words() {
        let t = "R1 is alkyl, aryl or haloalkyl; R2 is H.";
        assert!(chemistry_page(t.split_whitespace()));
        let t = "The resistor R2 is in series with R3, R4 and R5; aryl.";
        assert!(!chemistry_page(t.split_whitespace()));
        let t = "with respect to Q, Q*, R, R’, R%, R®, R?, and R™ unless";
        assert!(chemistry_page(t.split_whitespace()));
    }

    #[test]
    fn raised_small_glyphs_are_found() {
        // A "capital" 40 px tall, a raised digit 20 px tall at its top, and a comma low.
        let mut img = GrayImage::from_pixel(100, 50, Luma([255]));
        for (x0, x1, y0, y1) in [(5, 25, 5, 45), (28, 36, 5, 25), (40, 44, 38, 50)] {
            for y in y0..y1 {
                for x in x0..x1 {
                    img.put_pixel(x, y, Luma([0]));
                }
            }
        }
        assert_eq!(raised_groups(&img), vec![vec![(28, 5, 36, 25)]]);
    }
}
