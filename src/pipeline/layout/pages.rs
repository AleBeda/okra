//! Document-level page numbering (ADR-0017, ADR-0027).
//!
//! OCR misses many printed page numbers (Tesseract drops a lone single digit), but the
//! numbers it does find share one offset to the physical page index in most documents
//! (EP, DE, JP: 0; WO, FR: −1; US A1: −16, unnumbered drawing sheets). The most common
//! offset fills the gaps, up to a page whose number shows a different offset (a new
//! numbering, such as the search report at the end of a WO pamphlet).

use std::collections::HashMap;

/// An offset needs at least this many pages agreeing, and at least half the labelled pages.
const MIN_SUPPORT: usize = 3;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Numbering {
    /// printed − physical, if one was established.
    pub offset: Option<i64>,
    /// Pages whose found number agrees with the offset.
    pub support: usize,
    /// Pages that got their number from the offset.
    pub filled: usize,
}

/// `labels[i]` is the printed number found on physical page `i + 1`. Returns every page's
/// number (found or filled) and the evidence.
pub fn fill(labels: &[Option<String>]) -> (Vec<Option<String>>, Numbering) {
    let offsets: Vec<Option<i64>> = labels
        .iter()
        .enumerate()
        .map(|(i, l)| Some(l.as_ref()?.parse::<i64>().ok()? - (i as i64 + 1)))
        .collect();
    let mut counts: HashMap<i64, usize> = HashMap::new();
    for o in offsets.iter().flatten() {
        *counts.entry(*o).or_default() += 1;
    }
    let labelled = offsets.iter().flatten().count();
    let best = counts
        .iter()
        .max_by_key(|&(o, n)| (*n, -o.abs()))
        .filter(|&(_, &n)| n >= MIN_SUPPORT && 2 * n >= labelled);
    let Some((&offset, &support)) = best else {
        return (labels.to_vec(), Numbering::default());
    };

    let mut out = labels.to_vec();
    let mut filled = 0;
    let mut active = true;
    for (i, o) in offsets.iter().enumerate() {
        match o {
            Some(o) => active = *o == offset,
            None if active => {
                let n = i as i64 + 1 + offset;
                if n >= 1 {
                    out[i] = Some(n.to_string());
                    filled += 1;
                }
            }
            None => {}
        }
    }
    let numbering = Numbering {
        offset: Some(offset),
        support,
        filled,
    };
    (out, numbering)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(v: &[Option<u32>]) -> Vec<Option<String>> {
        v.iter().map(|n| n.map(|n| n.to_string())).collect()
    }

    #[test]
    fn gaps_are_filled_from_the_common_offset() {
        // WO: printed = physical − 1; the search report restarts at 1 on page 9.
        let found = labels(&[
            None,
            None,
            Some(2),
            Some(3),
            None,
            Some(5),
            None,
            Some(7),
            Some(1),
            None,
        ]);
        let (out, n) = fill(&found);
        assert_eq!(n.offset, Some(-1));
        assert_eq!(n.support, 4);
        assert_eq!(
            out,
            labels(&[
                None,
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                Some(5),
                Some(6),
                Some(7),
                Some(1),
                None
            ])
        );
    }

    #[test]
    fn no_offset_without_support() {
        let found = labels(&[None, Some(9), None, Some(4)]);
        let (out, n) = fill(&found);
        assert_eq!(n.offset, None);
        assert_eq!(out, found);
    }
}
