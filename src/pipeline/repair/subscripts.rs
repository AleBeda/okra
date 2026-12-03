//! Subscripts in chemical formulas of scanned pages (PLAN item 12). Tesseract reads a
//! formula word as one line of same-size letters and turns its small lowered digits into
//! letters or marks: `C₁-C₆` → `Ci-Cs`, `C,-C,`; `NH₄Cl` → `NH,Cl`. Read alone, each such
//! glyph comes out right. So: a word that looks like a garbled formula (`candidate`) has
//! its lowered small glyphs found in the image (`lowered_groups`), each read as a digit at
//! a few enlargements (`accept` keeps a digit only when the readings agree and one is
//! sure), and the digits put back where OCR left a mark (`rewrite`). Any doubt leaves the
//! word as OCR read it: a wrong digit in a formula is worse than a garbled one.
//! Trial on the five chemistry samples: 2 of 39 carbon ranges right before (WO2005011681A1
//! pp. 5–9); the two wrong digits the plain reading gave (`NH₂;`, a speckled `CH₂OH`)
//! are the cases `accept` rejects.

use image::{GrayImage, Luma};

/// What OCR makes of a subscript digit: punctuation, a small letter, or a digit.
const MARKS: &[char] = &[
    ',', ';', ':', '.', 'y', 's', 'i', 'g', 'e', 'z', '¢', '0', '1', '2', '3', '4', '5', '6', '7',
    '8', '9',
];

/// Enlargements a glyph is read at (2× suits Times subscripts; 3× alone read the small `4`
/// at confidence 14).
pub const SCALES: [u32; 3] = [2, 3, 4];

/// Confidence one reading must reach.
const SURE: f32 = 85.0;

/// A word that may be a formula with garbled subscripts: a carbon range (`C;-Cs`, `Ci.Cs`,
/// `C3-C,`) or a group followed by a mark (`CH,`, `SO,Cl,`, `NH;`).
pub fn candidate(word: &str) -> bool {
    let w = word.trim_start_matches(['(', '-', '—', '–']);
    let range = w.starts_with('C')
        && w[1..]
            .find(['-', '–', '.'])
            .is_some_and(|i| (1..=3).contains(&i) && w[1 + i..].chars().nth(1) == Some('C'));
    let group = ["CH", "NH", "SO", "CF", "CO", "CL", "Cl"]
        .iter()
        .any(|g| w.strip_prefix(g).is_some_and(|r| r.starts_with(MARKS)));
    range || group
}

/// An R-group label with a garbled subscript on its own (`Rs` is `R₅`, `Ry,` `R₁,`): only on
/// chemistry pages (`superscripts::chemistry_page`), where `Rs` is no series resistor.
pub fn group_label(word: &str) -> bool {
    let w = word.trim_start_matches(['(', '-', '—', '–']);
    let w = w.trim_end_matches([',', ';', '.', ')']);
    let mut c = w.chars();
    c.next() == Some('R')
        && c.clone().count() == 1
        && c.next().is_some_and(|m| "syiz,;123456789".contains(m))
}

/// Box of a glyph: x0, y0, x1, y1 (exclusive), in the word image.
pub type Glyph = (u32, u32, u32, u32);

/// The word image's subscripts, left to right, each the boxes of its glyphs (adjacent
/// digits make one number: `C₂₀`). A subscript is clearly shorter than the capitals and reaches their
/// baseline without reaching their top.
pub fn lowered_groups(word: &GrayImage) -> Vec<Vec<Glyph>> {
    let boxes = components(word);
    // Capitals (and ascenders) are the tallest glyphs; Tesseract's word box can be a few
    // pixels taller or shorter, so it is no measure.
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
        let lowered = b.3 as f32 > base as f32 - 0.05 * cap && b.1 as f32 > top as f32 + 0.3 * cap;
        // At least half a capital: subscripts measure 0.6–0.7 of one, a comma 0.4 (in
        // `CF₃CO₂,` a lower bound of 0.4 let the comma pass, read as a `3`).
        if gh < 0.5 * cap || gh > 0.85 * cap || !lowered {
            continue;
        }
        match groups.last_mut() {
            Some(g) if (b.0 as f32) < g.last().unwrap().2 as f32 + 0.25 * cap => g.push(b),
            _ => groups.push(vec![b]),
        }
    }
    groups
}

/// The digit a glyph's readings (one per `SCALES` entry: digit and confidence, or none)
/// agree on, if one of them is sure.
pub fn accept(reads: &[Option<(char, f32)>]) -> Option<char> {
    let mut found = reads.iter().flatten();
    let &(d, _) = found.clone().next()?;
    (found.clone().all(|r| r.0 == d) && found.any(|r| r.1 >= SURE)).then_some(d)
}

/// `glyph` of `word` enlarged `k` times with a white margin, to be read alone.
pub fn glyph_image(word: &GrayImage, glyph: Glyph, k: u32) -> GrayImage {
    let g = image::imageops::crop_imm(word, glyph.0, glyph.1, glyph.2 - glyph.0, glyph.3 - glyph.1)
        .to_image();
    let big = image::imageops::resize(
        &g,
        g.width() * k,
        g.height() * k,
        image::imageops::FilterType::Triangle,
    );
    let m = 10 * k;
    let mut out = GrayImage::from_pixel(big.width() + 2 * m, big.height() + 2 * m, Luma([255]));
    image::imageops::overlay(&mut out, &big, m as i64, m as i64);
    out
}

/// `word` with the subscript numbers (left to right) put where OCR left a mark after an
/// element (`Ci-Cs` + [1, 6] → `C₁-C₆`). The marks must match the numbers one to one, but
/// for a final punctuation mark that is the word's own (`CH,CN,` + [3] → `CH₃CN,`);
/// otherwise `None`.
pub fn rewrite(word: &str, numbers: &[String]) -> Option<String> {
    let c: Vec<char> = word.chars().collect();
    // A range whose end OCR split off into the next word (`Cjo-C 4`): no half repair.
    if word.ends_with("-C") || word.ends_with("–C") {
        return None;
    }
    // Slots: (start, end) of a mark right after an element letter or `)`.
    let mut slots = Vec::new();
    let mut i = 1;
    while i < c.len() {
        let after_element = c[i - 1].is_ascii_uppercase()
            || c[i - 1] == ')'
            || (matches!(c[i - 1], 'l' | 'r') && i >= 2 && c[i - 2].is_ascii_uppercase());
        // Right after the `C` ending a carbon range, any small letter is a garbled
        // subscript, not part of an element (`Cs-Cr,` is `C₆-C₂₄`, not chromium).
        let range_end = i >= 3 && c[i - 1] == 'C' && matches!(c[i - 2], '-' | '–');
        if (after_element && MARKS.contains(&c[i])) || (range_end && c[i].is_ascii_lowercase()) {
            // A second mark when it is a digit or a letter (`Cy1`, `C;1`, `C,g`), not
            // punctuation (`C,,`: the word's own comma).
            let second = |ch: char| MARKS.contains(&ch) && !",;:.".contains(ch);
            let end = if i + 1 < c.len() && second(c[i + 1]) {
                i + 2
            } else {
                i + 1
            };
            slots.push((i, end));
            i = end;
        } else {
            i += 1;
        }
    }
    // The end of a carbon range always has its number (`C₁-C,` would hide a lost one).
    let range_end = |s: usize| s >= 3 && c[s - 1] == 'C' && matches!(c[s - 2], '-' | '–');
    if slots.len() == numbers.len() + 1
        && slots.last().is_some_and(|&(s, e)| {
            e == c.len() && e - s == 1 && ",;.:".contains(c[s]) && !range_end(s)
        })
    {
        slots.pop();
    }
    if slots.len() != numbers.len() || numbers.is_empty() {
        return None;
    }
    let mut out = String::new();
    let mut at = 0;
    for (k, (&(s, mut e), n)) in slots.iter().zip(numbers).enumerate() {
        // A number of two digits can have left two marks (`C,-C,,` is `C₁-C₂₀`, not
        // `C₁-C₂₀,`): take a mark that follows, up to the next slot.
        let next = slots.get(k + 1).map_or(c.len(), |t| t.0);
        while e - s < n.chars().count() && e < next && MARKS.contains(&c[e]) {
            e += 1;
        }
        out.extend(&c[at..s]);
        out.extend(n.chars().map(subscript));
        at = e;
    }
    out.extend(&c[at..]);
    // A carbon range's dash OCR read as a dot: `C₁.C₆` → `C₁-C₆`.
    let mut fixed = String::new();
    let o: Vec<char> = out.chars().collect();
    for (k, &ch) in o.iter().enumerate() {
        let range_dot = ch == '.' && k > 0 && is_subscript(o[k - 1]) && o.get(k + 1) == Some(&'C');
        fixed.push(if range_dot { '-' } else { ch });
    }
    (fixed != word).then_some(fixed)
}

fn subscript(d: char) -> char {
    char::from_u32('₀' as u32 + d.to_digit(10).unwrap_or(0)).unwrap_or(d)
}

fn is_subscript(c: char) -> bool {
    ('₀'..='₉').contains(&c)
}

/// Boxes of the 8-connected dark components (specks of under 7 pixels dropped), by x.
pub(super) fn components(img: &GrayImage) -> Vec<Glyph> {
    let (w, h) = img.dimensions();
    let dark = |x: u32, y: u32| img.get_pixel(x, y)[0] < 128;
    let mut seen = vec![false; (w * h) as usize];
    let mut out = Vec::new();
    for y0 in 0..h {
        for x0 in 0..w {
            if seen[(y0 * w + x0) as usize] || !dark(x0, y0) {
                continue;
            }
            let (mut b, mut stack) = ((x0, y0, x0, y0), vec![(x0, y0)]);
            seen[(y0 * w + x0) as usize] = true;
            while let Some((x, y)) = stack.pop() {
                b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
                for (dx, dy) in [
                    (-1, -1),
                    (0, -1),
                    (1, -1),
                    (-1, 0),
                    (1, 0),
                    (-1, 1),
                    (0, 1),
                    (1, 1),
                ] {
                    let (xx, yy) = (x as i64 + dx, y as i64 + dy);
                    if xx < 0 || yy < 0 || xx >= w as i64 || yy >= h as i64 {
                        continue;
                    }
                    let (xx, yy) = (xx as u32, yy as u32);
                    if !seen[(yy * w + xx) as usize] && dark(xx, yy) {
                        seen[(yy * w + xx) as usize] = true;
                        stack.push((xx, yy));
                    }
                }
            }
            if (b.2 - b.0 + 1) * (b.3 - b.1 + 1) > 6 {
                out.push((b.0, b.1, b.2 + 1, b.3 + 1));
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn formula_words_are_candidates() {
        for w in [
            "Ci-Cs",
            "C,-C,",
            "C;.Cs",
            "C3-C,",
            "Cy1-Cs",
            "(C;-Cs",
            "CH,",
            "SO,CL,,",
            "NH,Cl.",
            "—SO,C,-C,",
        ] {
            assert!(candidate(w), "{w}");
        }
        for w in ["Cable", "CH", "C-section", "Claim", "CPU,"] {
            assert!(!candidate(w), "{w}");
        }
    }

    #[test]
    fn digits_go_where_ocr_left_marks() {
        assert_eq!(rewrite("Ci-Cs", &n(&["1", "6"])).as_deref(), Some("C₁-C₆"));
        assert_eq!(rewrite("C,-C,", &n(&["1", "4"])).as_deref(), Some("C₁-C₄"));
        assert_eq!(rewrite("Cy1-Cs", &n(&["1", "6"])).as_deref(), Some("C₁-C₆"));
        assert_eq!(rewrite("C1.Ce", &n(&["1", "6"])).as_deref(), Some("C₁-C₆"));
        assert_eq!(rewrite("C3-C7", &n(&["3", "7"])).as_deref(), Some("C₃-C₇"));
        assert_eq!(rewrite("NH,Cl", &n(&["4"])).as_deref(), Some("NH₄Cl"));
        assert_eq!(rewrite("NH,Cl.", &n(&["4"])).as_deref(), Some("NH₄Cl."));
        assert_eq!(rewrite("CH,CN,", &n(&["3"])).as_deref(), Some("CH₃CN,"));
        assert_eq!(
            rewrite("SO,CL,,", &n(&["2", "2"])).as_deref(),
            Some("SO₂CL₂,")
        );
        assert_eq!(
            rewrite("—SO,C,-C,", &n(&["2", "1", "4"])).as_deref(),
            Some("—SO₂C₁-C₄")
        );
        assert_eq!(
            rewrite("C1-C10", &n(&["1", "10"])).as_deref(),
            Some("C₁-C₁₀")
        );
    }

    #[test]
    fn a_mismatch_leaves_the_word_and_letters_end_a_range() {
        assert_eq!(
            rewrite("C,-C,,", &n(&["1", "20"])).as_deref(),
            Some("C₁-C₂₀")
        );
        assert_eq!(
            rewrite("C,-C,,,", &n(&["6", "24"])).as_deref(),
            Some("C₆-C₂₄,")
        );
        assert_eq!(rewrite("Cjo-C", &n(&["10"])), None);
        assert_eq!(
            rewrite("Cs-Cr,", &n(&["6", "24"])).as_deref(),
            Some("C₆-C₂₄")
        );
        assert_eq!(rewrite("Ci-Cs", &n(&["1"])), None);
        assert_eq!(rewrite("CH,", &n(&[])), None);
        assert_eq!(rewrite("CO,", &n(&["2", "2"])), None);
        assert_eq!(rewrite("C,-C,", &n(&["1"])), None);
        assert_eq!(
            rewrite("C,g-Cs,", &n(&["6", "24"])).as_deref(),
            Some("C₆-C₂₄")
        );
    }

    #[test]
    fn a_digit_needs_agreement_and_one_sure_reading() {
        let r = |d: char, c: f32| Some((d, c));
        assert_eq!(accept(&[r('4', 97.0), r('4', 14.0), None]), Some('4'));
        assert_eq!(accept(&[r('2', 60.0), r('3', 55.0), r('2', 63.0)]), None);
        assert_eq!(accept(&[r('3', 59.0), r('3', 45.0), r('3', 34.0)]), None);
        assert_eq!(accept(&[None, None, None]), None);
    }

    #[test]
    fn lowered_small_glyphs_are_found() {
        // Two "capitals" 40 px tall and a "subscript" 20 px tall sitting on the baseline.
        let mut img = GrayImage::from_pixel(100, 50, Luma([255]));
        for (x0, x1, y0, y1) in [(5, 25, 5, 45), (30, 38, 28, 48), (50, 70, 5, 45)] {
            for y in y0..y1 {
                for x in x0..x1 {
                    img.put_pixel(x, y, Luma([0]));
                }
            }
        }
        let g = lowered_groups(&img);
        assert_eq!(g, vec![vec![(30, 28, 38, 48)]]);
    }
}
