//! Running headers and footers of journals and other non-patent literature (docs/NPL.md
//! §7 step 3), which the patent-tuned margin search misses: lines without digits
//! (`K. B. Min, J. Seo: Efficient Typing on …`), wide lines (`VOLUME 9, 2021 75189`), and
//! page numbers at the outer corner, 5 digits long or `N of M` (`Sensors 2021, 21, 3580
//! 6 of 18`). Pure functions; the document-level pass is `layout::running_lines`.

use std::collections::HashMap;

/// A line's text for comparison across pages: lowercase, digits masked, spaces collapsed.
pub fn key(text: &str) -> String {
    let masked: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_digit() {
                '#'
            } else {
                c.to_lowercase().next().unwrap_or(c)
            }
        })
        .collect();
    masked.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Two keys are the same running line if they share this share of their words (`volume #,
/// ####` on the first page, `volume #, #### #####` with the page number on the others).
const SIMILAR: f32 = 0.6;

pub fn similar(a: &str, b: &str) -> bool {
    use std::collections::HashSet;
    let (a, b): (HashSet<&str>, HashSet<&str>) = (a.split(' ').collect(), b.split(' ').collect());
    let all = a.union(&b).count().max(1) as f32;
    a.intersection(&b).count() as f32 / all >= SIMILAR
}

/// Whether a line is a whole sentence: a capital, eight words or more, a full stop. Lines of
/// one pattern at two pages' ends (`In view of claim 5, reference is made to paragraphs
/// [0171] and [0203].`, claim 9 on the next page) are text; a sentence that runs on every page
/// (a licence notice) is word for word the same (PLAN 55).
pub fn sentence(text: &str) -> bool {
    let t = text.trim();
    t.ends_with('.')
        && t.chars().next().is_some_and(char::is_uppercase)
        && t.split_whitespace().count() >= 8
}

/// Pages a top or bottom line must recur on to be a running header or footer: 3, or 2 in
/// a short document (journals alternate two headers on even and odd pages).
pub fn needed(pages: usize) -> usize {
    if pages >= 6 { 3 } else { 2 }
}

/// The page number in a running header or footer line: an all-digit word (1–5 digits) at
/// either end of a line that also has a word (`75189`, `6710 Multimed Tools Appl …`,
/// `… detection during… 823`), the line itself (`823`), or a final `N of M`.
pub fn edge_number(text: &str) -> Option<u32> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let num = |w: &str| {
        (!w.is_empty()
            && w.len() <= 5
            && !w.starts_with('0')
            && w.bytes().all(|b| b.is_ascii_digit()))
        .then(|| w.parse().ok())
        .flatten()
    };
    match words.as_slice() {
        [] => None,
        [one] => num(one),
        [.., n, of, _] if of.eq_ignore_ascii_case("of") && num(n).is_some() => num(n),
        [first, .., last] => {
            let wordy = words
                .iter()
                .any(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 3);
            if !wordy {
                return None;
            }
            num(last).or_else(|| num(first))
        }
    }
}

/// Of the page numbers found (`found[i]` on physical page `i + 1`), those that agree with
/// the most common offset to the physical page, supported by at least 2 pages and half of
/// those with a number: a sequence, not a year or volume repeated on every page.
pub fn sequence(found: &[Option<u32>]) -> Vec<Option<u32>> {
    let mut offsets: HashMap<i64, usize> = HashMap::new();
    for (i, n) in found.iter().enumerate() {
        if let Some(n) = n {
            *offsets.entry(i64::from(*n) - i as i64).or_default() += 1;
        }
    }
    let with = found.iter().flatten().count();
    let best = offsets
        .into_iter()
        .max_by_key(|&(o, c)| (c, -o))
        .filter(|&(_, c)| c >= 2 && 2 * c >= with);
    found
        .iter()
        .enumerate()
        .map(|(i, n)| n.filter(|&n| best.is_some_and(|(o, _)| i64::from(n) - i as i64 == o)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_are_told_from_headers() {
        assert!(sentence(
            "In view of claim 5, reference is made, e.g., to paragraphs [0171] and [0204]."
        ));
        assert!(!sentence(
            "K. B. Min, J. Seo: Efficient Typing on Ultrasmall Touch Screens"
        ));
        assert!(!sentence("Page 3 of 7."));
    }

    #[test]
    fn keys_mask_numbers() {
        assert_eq!(key("VOLUME 9,  2021 75189"), "volume #, #### #####");
        assert_eq!(
            key("Sensors 2021, 21, 3580 6 of 18"),
            "sensors ####, ##, #### # of ##"
        );
    }

    #[test]
    fn similar_running_lines() {
        assert!(similar(
            &key("VOLUME 9, 2021"),
            &key("VOLUME 9, 2021 75189")
        ));
        assert!(!similar(&key("1 Introduction"), &key("2 Related work")));
    }

    #[test]
    fn page_numbers_at_the_edges() {
        assert_eq!(edge_number("VOLUME 9, 2021 75189"), Some(75189));
        assert_eq!(
            edge_number("6710 Multimed Tools Appl (2015) 74:6709–6728"),
            Some(6710)
        );
        assert_eq!(
            edge_number("Automated gaze‑based mind wandering detection during… 823"),
            Some(823)
        );
        assert_eq!(edge_number("Sensors 2021, 21, 3580 6 of 18"), Some(6));
        assert_eq!(edge_number("823"), Some(823));
        // A header without a page number; numbers without words (column numbers).
        assert_eq!(edge_number("K. B. Min, J. Seo: Efficient Typing"), None);
        assert_eq!(edge_number("5 5,913,228 6"), None);
    }

    #[test]
    fn only_a_sequence_counts() {
        // Pages 2..5 numbered 75188.. (page 1 unnumbered); a stray number left out.
        let found = [None, Some(75188), Some(75189), Some(9), Some(75191)];
        assert_eq!(
            sequence(&found),
            [None, Some(75188), Some(75189), None, Some(75191)]
        );
        // A year on every page is no sequence.
        assert_eq!(
            sequence(&[Some(2014), Some(2014), Some(2014)]),
            [None, None, None]
        );
    }
}
