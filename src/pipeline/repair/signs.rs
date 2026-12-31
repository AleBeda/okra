//! Bullets of a list read as something else (PLAN 55, ADR-0217): Tesseract's English model has
//! no bullet and reads `•` and `▪` as `»`, `=`, `+`, `*`, `°` or `e`, a small ring as `o`, or
//! misses them. The page image settles it: a line's first sign, alone before its text, that is
//! a small filled disc or square, or a small ring, at mid-height. So with dashes: a `–`
//! standing alone is mostly read `—`, and its length on the page tells.

use crate::pipeline::ocr::{Line, PageText, Word};
use image::GrayImage;

/// The two bullets okra writes, whatever sign is printed: a filled one, and the ring of a list
/// inside a list.
pub const BULLET: &str = "•";
pub const RING: &str = "◦";

/// The bullet `c` stands for, if it is one: as printed (`●`, `▪`, `‣`) or as a symbol font's
/// character in a PDF's own text.
fn bullet_sign(c: char) -> Option<&'static str> {
    match c {
        '•' | '▪' | '●' | '∙' | '·' | '‣' | '⁃' | '\u{f0b7}' | '\u{f0a7}' | '\u{f0d8}' => {
            Some(BULLET)
        }
        '◦' | '○' | '∘' => Some(RING),
        _ => None,
    }
}

/// A list item's text as okra's bullet and the rest, also printed without a space (`●Curve`).
/// After a `·` or a ring only a space and a word of two letters (after a ring also `A housing`):
/// `· 5` may be a product, `○ ×` a table's marks.
pub fn item(text: &str) -> Option<(&'static str, &str)> {
    let first = text.chars().next()?;
    let sign = bullet_sign(first)?;
    let rest = &text[first.len_utf8()..];
    let next = rest.split_whitespace().next()?;
    let sure = sign == BULLET && first != '·' && next.contains(char::is_alphanumeric);
    let word = letters(next) >= 2 || sign == RING && starts_text(rest);
    (sure || word && rest.starts_with(' ')).then_some((sign, rest.trim_start()))
}

/// Whether the word is a sign of an item under another where it stands in a list: a dash, or the
/// `o` of a word processor's second bullet.
pub fn sub_sign(t: &str) -> bool {
    matches!(t, "-" | "–" | "—" | "o")
}

fn letters(word: &str) -> usize {
    word.chars().filter(|c| c.is_alphabetic()).count()
}

/// Whether the text starts with a word of two letters, or one of a letter and such a word
/// (`A housing`).
fn starts_text(text: &str) -> bool {
    let mut words = text.split_whitespace();
    words.next().is_some_and(|w| {
        letters(w) >= 2
            || letters(w) == w.chars().count() && words.next().is_some_and(|w| letters(w) >= 2)
    })
}

/// The text of a paragraph that starts with a dash as a list item does (`- a hinge`, not
/// `- 10 -`).
pub fn dash_item(text: &str) -> Option<&str> {
    let (sign, item) = text.split_once(' ')?;
    (matches!(sign, "-" | "–" | "—") && starts_text(item)).then_some(item)
}

/// In a PDF's own text the ring of a list in a list is often typed as the letter `o` (Word's
/// second bullet): alone at a line's start, with much more than a space after it.
pub fn typed_rings(lines: &mut [Line]) {
    for l in lines {
        if let [first, next, ..] = &mut l.words[..]
            && first.text == "o"
            && next.x0 - first.x1 > 0.7 * (next.y1 - next.y0)
            && next.text.starts_with(char::is_alphabetic)
        {
            first.text = RING.into();
        }
    }
}

/// Whether the word is a filled bullet alone.
pub fn lone_bullet(t: &str) -> bool {
    let mut chars = t.chars();
    let sign = chars.next().filter(|&c| c != '·').and_then(bullet_sign);
    sign == Some(BULLET) && chars.next().is_none()
}

/// Whether the line is a list item's first.
pub fn opens_item(line: &Line) -> bool {
    is_bullet(line) && item(&line.text()).is_some()
}

fn is_bullet(line: &Line) -> bool {
    let first = line.words.first().and_then(|w| w.text.chars().next());
    first.is_some_and(|c| bullet_sign(c).is_some())
}

/// What a bullet is read as. Another sign is one only in the column of a sure one (`missed`):
/// a speck or a printed `.` alone is none.
const READ_AS: &[&str] = &[
    "•", "▪", "»", "«", "=", "+", "*", "°", "¢", "®", "©", "·", "¥", ">", "<", "~", "■", "#", "e",
    "o", "s", "=»", "»=", "+»", "°*", "**",
];

/// A bullet's height and width, as shares of its line's height; a ring's at most.
const SIZE: std::ops::RangeInclusive<f32> = 0.12..=0.6;
const RING_SIZE: f32 = 0.4;
/// The share of its box a disc fills (0.79; the smallest, 9 pixels wide, 0.68) or a square (1).
const FILLED: f32 = 0.67;
/// Where a bullet's middle stands in its line, from the top (0.38 to 0.5 as a rule). A printed
/// asterisk stands higher, at 0.25 or less.
const MIDDLE: std::ops::RangeInclusive<f32> = 0.3..=0.8;

/// A bullet's ink: from `x0` to `x1` on the page.
#[derive(Clone, Copy)]
struct Ink {
    x0: f32,
    x1: f32,
    sign: &'static str,
}

/// The bullet that is all the ink in the box `[x0, y0, x1, y1]`, if it is one.
fn bullet(image: &GrayImage, [x0, y0, x1, y1]: [f32; 4]) -> Option<Ink> {
    let (w, h) = image.dimensions();
    let (x0, y0) = (x0.max(0.0) as u32, y0.max(0.0) as u32);
    let (x1, y1) = ((x1.max(0.0) as u32).min(w), (y1.max(0.0) as u32).min(h));
    let ink: Vec<(u32, u32)> = (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| image.get_pixel(x, y).0[0] < 128)
        .collect();
    let (left, right) = (
        ink.iter().map(|p| p.0).min()?,
        ink.iter().map(|p| p.0).max()?,
    );
    let (top, bottom) = (
        ink.iter().map(|p| p.1).min()?,
        ink.iter().map(|p| p.1).max()?,
    );
    let (bw, bh) = ((right - left + 1) as f32, (bottom - top + 1) as f32);
    let height = (y1 - y0) as f32;
    let middle = ((top + bottom) as f32 / 2.0 - y0 as f32) / height;
    let round = SIZE.contains(&(bw / height))
        && SIZE.contains(&(bh / height))
        && (0.75..=1.33).contains(&(bw / bh))
        && MIDDLE.contains(&middle);
    // A ring: nothing in its middle, ink on all four sides of it.
    let ring = || {
        let (cx, cy) = ((left + right) / 2, (top + bottom) / 2);
        let (rx, ry) = ((right - left) / 6, (bottom - top) / 6);
        let inked = |f: &dyn Fn(u32, u32) -> bool| ink.iter().any(|&(x, y)| f(x, y));
        bw.max(bh) / height <= RING_SIZE
            && !inked(&|x, y| x.abs_diff(cx) <= rx && y.abs_diff(cy) <= ry)
            && inked(&|x, y| x < cx && y == cy)
            && inked(&|x, y| x > cx && y == cy)
            && inked(&|x, y| x == cx && y < cy)
            && inked(&|x, y| x == cx && y > cy)
    };
    let sign = if !round {
        return None;
    } else if ink.len() as f32 / (bw * bh) >= FILLED {
        BULLET
    } else if ring() {
        RING
    } else {
        return None;
    };
    Some(Ink {
        x0: left as f32,
        x1: right as f32 + 1.0,
        sign,
    })
}

/// The top and bottom of a line's first words: one word may be all small letters.
fn band(words: &[Word]) -> (f32, f32) {
    let first = || words.iter().take(3);
    (
        first().map(|w| w.y0).fold(f32::MAX, f32::min),
        first().map(|w| w.y1).fold(f32::MIN, f32::max),
    )
}

/// Rewrites the page's misread bullets and puts back those OCR missed; returns how many.
pub fn bullets(image: &GrayImage, text: &mut PageText) -> usize {
    let mut found: Vec<Ink> = Vec::new();
    let quoted = quoted(&text.lines().collect::<Vec<_>>());
    let lines = text.paragraphs.iter_mut().flat_map(|p| &mut p.lines);
    for (l, quoted) in lines.zip(quoted) {
        let [first, rest @ ..] = &mut l.words[..] else {
            continue;
        };
        let Some(next) = rest.first() else { continue };
        let (y0, y1) = band(rest);
        let height = y1 - y0;
        let words = rest.iter().any(|w| w.text.contains(char::is_alphabetic));
        if quoted || !words || !READ_AS.contains(&&*first.text) {
            continue;
        }
        if next.x0 - first.x1 < 0.2 * height {
            continue;
        }
        if let Some(b) = bullet(image, [first.x0 - 0.2 * height, y0, next.x0 - 3.0, y1]) {
            first.text = b.sign.into();
            found.push(b);
        }
    }
    let n = found.len();
    n + text
        .paragraphs
        .iter_mut()
        .flat_map(|p| &mut p.lines)
        .filter_map(|l| missed(image, l, &found))
        .count()
}

/// For each line, whether it starts with the asterisk of a search report's passage
/// (`* page 3, line 4 - page 5, line 6 *`), closed on the line or one of the next few.
fn quoted(lines: &[&Line]) -> Vec<bool> {
    let opens = |l: &Line| l.words.first().is_some_and(|w| w.text == "*");
    let closes = |l: &Line| l.words.len() > 1 && l.words[l.words.len() - 1].text.ends_with('*');
    (0..lines.len())
        .map(|i| {
            let next = lines[i + 1..].iter().take(5).take_while(|l| !opens(l));
            opens(lines[i]) && (closes(lines[i]) || next.into_iter().any(|l| closes(l)))
        })
        .collect()
}

/// Puts back a bullet OCR missed, read as another sign (`-`), or took for a part of the line's
/// first word (`auser` for `• a user`): ink like a bullet's straight below or above one `found`
/// on the page, before two words or more (not the dot of a drawing's line at its numeral).
fn missed(image: &GrayImage, line: &mut Line, found: &[Ink]) -> Option<()> {
    let first = line.words.first()?;
    let word = |w: &&Word| w.text.chars().any(char::is_alphabetic);
    if is_bullet(line) || line.words.iter().filter(word).count() < 2 {
        return None;
    }
    let (y0, y1) = band(&line.words);
    let height = y1 - y0;
    let inked = |x: u32| {
        (y0.max(0.0) as u32..(y1.max(0.0) as u32).min(image.height()))
            .any(|y| image.get_pixel(x, y).0[0] < 128)
    };
    let ink = found.iter().find_map(|b| {
        // The text starts at the bullet or a little to its right.
        if !(-0.3 * height..3.0 * height).contains(&(first.x0 - b.x0)) {
            return None;
        }
        let margin = 0.2 * height;
        let ink = bullet(image, [b.x0 - margin, y0, b.x1 + margin, y1])?;
        let size = (ink.x1 - ink.x0) / (b.x1 - b.x0);
        // Clear space after it, or it is the first letter of a word.
        let after = ink.x1 as u32..((ink.x1 + margin) as u32).min(image.width());
        let alone = !after.into_iter().any(inked);
        (alone && ink.sign == b.sign && (0.7..=1.4).contains(&size)).then_some(ink)
    })?;
    let mut sign = first.clone();
    (sign.x0, sign.x1, sign.text) = (ink.x0, ink.x1, ink.sign.into());
    // The first word was the bullet alone.
    let word = &mut line.words[0];
    if word.text.chars().count() <= 2 && word.x1 < ink.x1 + 0.2 * height {
        *word = sign;
        return Some(());
    }
    // The first word without the bullet: from its own ink on, and without the sign the bullet
    // was read as.
    if word.x0 < ink.x1 {
        let end = (word.x1.max(0.0) as u32).min(image.width());
        word.x0 = (ink.x1 as u32..end).find(|&x| inked(x))? as f32;
        let read = word.text.trim_start_matches([
            '»', '«', '=', '+', '*', '°', '¢', '®', '©', '·', '>', '~', '-',
        ]);
        if !read.is_empty() {
            word.text = read.into();
        }
    }
    line.words.insert(0, sign);
    Some(())
}

/// The longest `–`, as a share of the height of the word beside it: half an em against a
/// capital's 0.7 em is 0.7 to 0.8, `—` 1.3 or more.
const SHORT_DASH: f32 = 1.05;
/// And after a word, as a share of the mean width of the line's letters: `–` 1.0 to 1.5, `—` 1.8 to
/// 2.2 (the `—` of a US front page's narrow type is only as long as its capitals are high). In a
/// formula a minus is as wide.
const NARROW_DASH: f32 = 1.7;

/// Rewrites `—` standing alone as `–` where its ink is that short; returns how many.
pub fn dashes(image: &GrayImage, text: &mut PageText) -> usize {
    let (w, h) = image.dimensions();
    let mut n = 0;
    for l in text.paragraphs.iter_mut().flat_map(|p| &mut p.lines) {
        let Some(height) = crate::pipeline::layout::median(
            l.words
                .iter()
                .filter(|w| w.text.chars().any(char::is_alphanumeric))
                .map(|w| w.y1 - w.y0)
                .collect(),
        ) else {
            continue;
        };
        let (width, signs) = l
            .words
            .iter()
            .filter(|w| w.text.chars().any(char::is_alphanumeric))
            .fold((0.0, 0), |(width, n), w| {
                (width + w.x1 - w.x0, n + w.text.chars().count())
            });
        let narrow = NARROW_DASH * width / signs as f32;
        for i in 0..l.words.len() {
            if l.words[i].text != "—" {
                continue;
            }
            let after_word = i > 0 && letters(&l.words[i - 1].text) > 2;
            let word = &mut l.words[i];
            let columns = |x: u32| {
                (word.y0.max(0.0) as u32..(word.y1.max(0.0) as u32 + 1).min(h))
                    .any(|y| image.get_pixel(x, y).0[0] < 128)
            };
            let (x0, x1) = (
                word.x0.max(0.0) as u32,
                (word.x1.max(0.0) as u32 + 1).min(w),
            );
            let inked: Vec<u32> = (x0..x1).filter(|&x| columns(x)).collect();
            let (Some(&a), Some(&b)) = (inked.first(), inked.last()) else {
                continue;
            };
            let mut dash = b - a + 1;
            let mut short = SHORT_DASH * height;
            if after_word {
                // The word's box may cut the dash: to the ends of its ink.
                dash += (0..a).rev().take_while(|&x| columns(x)).count() as u32;
                dash += (b + 1..w).take_while(|&x| columns(x)).count() as u32;
                short = short.min(narrow);
            }
            if (dash as f32) < short {
                word.text = "–".into();
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::Paragraph;
    use image::Luma;

    fn word(t: &str, x0: f32, x1: f32, y0: f32) -> Word {
        Word {
            text: t.into(),
            x0,
            y0,
            x1,
            y1: y0 + 30.0,
            style: Default::default(),
        }
    }

    /// A page of `lines`, each a list of words, with ink where `ink` says.
    fn page(ink: impl Fn(i32, i32) -> bool, lines: Vec<Vec<Word>>) -> Vec<String> {
        let mut image = GrayImage::from_pixel(400, 200, Luma([255]));
        for (x, y, p) in image.enumerate_pixels_mut() {
            if ink(x as i32, y as i32) {
                p.0[0] = 0;
            }
        }
        let lines = lines.into_iter().map(|words| Line { words }).collect();
        let mut text = PageText {
            paragraphs: vec![Paragraph { lines }],
            ..Default::default()
        };
        bullets(&image, &mut text);
        dashes(&image, &mut text);
        text.lines().map(Line::text).collect()
    }

    fn read(first: &str, ink: impl Fn(i32, i32) -> bool) -> String {
        // The sign's ink around (30, 30), its line's next word from x 60, 30 pixels high.
        let words = vec![
            word(first, 24.0, 36.0, 15.0),
            word("definition", 60.0, 180.0, 15.0),
        ];
        let line = page(|x, y| ink(x - 30, y - 30), vec![words]).remove(0);
        line.split(' ').next().unwrap_or_default().into()
    }

    #[test]
    fn bullets_ocr_missed() {
        // Four items, bullets at x 30: the first read as `»`, the second joined to its word
        // (whose own ink starts at x 60), the third not read, the fourth a dash. The last line
        // has a word's ink there.
        let disc = |x: i32, y: i32, cy: i32| (x - 30).pow(2) + (y - cy).pow(2) <= 30;
        let ink = |x: i32, y: i32| {
            [30, 60, 90, 120].iter().any(|&cy| disc(x, y, cy))
                || (60..70).contains(&x) && (45..75).contains(&y)
                || (24..90).contains(&x) && (140..160).contains(&y)
        };
        let rest = |y0| {
            [
                word("user", 100.0, 150.0, y0),
                word("panel", 160.0, 220.0, y0),
            ]
        };
        let line = |first: Word, y0| [vec![first], rest(y0).to_vec()].concat();
        let read = page(
            ink,
            vec![
                line(word("»", 24.0, 36.0, 15.0), 15.0),
                line(word("auser", 24.0, 90.0, 45.0), 45.0),
                line(word("the", 60.0, 90.0, 75.0), 75.0),
                line(word("-", 24.0, 36.0, 105.0), 105.0),
                line(word("then", 24.0, 90.0, 135.0), 135.0),
            ],
        );
        assert_eq!(
            read,
            [
                "• user panel",
                "• auser user panel",
                "• the user panel",
                "• user panel",
                "then user panel"
            ]
        );
    }

    #[test]
    fn rings_typed_as_a_letter() {
        let line = |gap: f32, next: &str| Line {
            words: vec![
                word("o", 0.0, 12.0, 0.0),
                word(next, 12.0 + gap, 200.0, 0.0),
            ],
        };
        let mut lines = [
            line(40.0, "Arithmetic"),
            line(8.0, "acqua"),
            line(40.0, "2"),
        ];
        typed_rings(&mut lines);
        assert_eq!(lines.map(|l| l.text()), ["◦ Arithmetic", "o acqua", "o 2"]);
    }

    #[test]
    fn signs_that_are_no_bullets() {
        let disc = |cx: i32, cy: i32| move |x: i32, y: i32| (x - cx).pow(2) + (y - cy).pow(2) <= 30;
        let line = |words: &[&str], y0: f32| {
            let words = words.iter().enumerate();
            words
                .map(|(i, t)| word(t, 24.0 + 60.0 * i as f32, 36.0 + 60.0 * i as f32, y0))
                .collect::<Vec<_>>()
        };
        // An asterisk, raised; one that opens a search report's passage; a page number's signs.
        let raised = page(disc(30, 21), vec![line(&["*", "Form", "1200"], 15.0)]);
        assert_eq!(raised, ["* Form 1200"]);
        let passage = vec![
            line(&["*", "page", "3", "-"], 15.0),
            line(&["page", "5", "*"], 45.0),
        ];
        assert_eq!(page(disc(30, 30), passage)[0], "* page 3 -");
        assert_eq!(
            page(disc(30, 30), vec![line(&["°", "12", "°"], 15.0)]),
            ["° 12 °"]
        );
        // A word's first letter under a bullet: ink goes on right after it.
        let ink = |x: i32, y: i32| {
            disc(30, 30)(x, y) || disc(30, 60)(x, y) || (37..90).contains(&x) && y == 60
        };
        let lines = vec![
            line(&["»", "first", "item"], 15.0),
            line(&["and", "the", "rest"], 45.0),
        ];
        assert_eq!(page(ink, lines), ["• first item", "and the rest"]);
    }

    #[test]
    fn list_items() {
        assert_eq!(item("● The value"), Some((BULLET, "The value")));
        assert_eq!(item("●Curve: a"), Some((BULLET, "Curve: a")));
        assert_eq!(item("\u{f0b7} 5 mm"), Some((BULLET, "5 mm")));
        assert_eq!(item("○ Position = 0"), Some((RING, "Position = 0")));
        // A product, a table's marks, a bullet alone.
        assert_eq!(item("· 5"), None);
        assert_eq!(item("○ × ○"), None);
        assert_eq!(item("◦ A housing"), Some((RING, "A housing")));
        assert_eq!(item("• "), None);
        assert_eq!(dash_item("– a hinge"), Some("a hinge"));
        assert_eq!(dash_item("- 10 -"), None);
    }

    #[test]
    fn dashes_by_their_length() {
        // The box is 12 wide in `read`: a dash 11 long beside a word 30 high.
        assert_eq!(read("—", |x, y| x.abs() <= 5 && y.abs() <= 1), "–");
        assert_eq!(read("—", |_, _| false), "—");
    }

    #[test]
    fn bullets_by_their_ink() {
        assert_eq!(read("»", |x, y| x * x + y * y <= 30), "•");
        assert_eq!(read("=", |x, y| x.abs() <= 4 && y.abs() <= 4), "•");
        // The ring of a list inside a list, not a letter `o` of this height.
        let ring =
            |r: i32| move |x: i32, y: i32| (r * r - 3 * r..=r * r).contains(&(x * x + y * y));
        assert_eq!(read("o", ring(5)), "◦");
        assert_eq!(read("o", ring(8)), "o");
        // A printed `=`, `+` and `e` stay.
        let equals = |x: i32, y: i32| x.abs() <= 8 && (y.abs() == 3 || y.abs() == 4);
        assert_eq!(read("=", equals), "=");
        assert_eq!(
            read("+", |x, y| x.abs() <= 1 && y.abs() <= 7
                || y.abs() <= 1 && x.abs() <= 7),
            "+"
        );
        assert_eq!(
            read("e", |x, y| (36..=81).contains(&(x * x + y * y))
                || y == 0 && x.abs() < 9),
            "e"
        );
        // A word that is no misread bullet is not looked at.
        assert_eq!(read("1", |x, y| x * x + y * y <= 30), "1");
    }
}
