//! Document-level page numbering (ADR-0017, ADR-0027).
//!
//! OCR misses many printed page numbers (Tesseract drops a lone single digit), but the
//! numbers it does find share one offset to the physical page index in most documents
//! (EP, DE, JP: 0; WO, FR: −1; US A1: −16, unnumbered drawing sheets). The most common
//! offset fills the gaps, up to a page whose number shows a different offset (a new
//! numbering, such as the search report at the end of a WO pamphlet). In a numbered
//! document, the unnumbered pages before the first numbered one are cover pages (owner,
//! ADR-0027), so they don't repeat the numbers that follow.

use std::collections::HashMap;

/// An offset needs at least this many pages agreeing, and at least half the labelled pages.
const MIN_SUPPORT: usize = 3;

/// A page's number for the page marker.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub enum PageNumber {
    /// Printed on the page (or filled from the document's numbering).
    Printed(String),
    /// k-th unnumbered page at the start of a numbered document.
    Cover(usize),
    /// A drawing sheet, with its sheet number and count if known (ADR-0041).
    Drawing(Option<(u32, u32)>),
}

impl PageNumber {
    /// Marker text: `page 4`, `cover page 1`.
    pub fn marker(&self) -> String {
        match self {
            PageNumber::Printed(n) => format!("page {n}"),
            PageNumber::Cover(k) => format!("cover page {k}"),
            PageNumber::Drawing(Some((n, m))) => format!("drawing sheet {n}/{m}"),
            PageNumber::Drawing(None) => "drawing sheet".into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Numbering {
    /// printed − physical, if one was established.
    pub offset: Option<i64>,
    /// Pages whose found number agrees with the offset.
    pub support: usize,
    /// Pages that got their number from the offset.
    pub filled: usize,
    /// Unnumbered pages at the start, marked as cover pages.
    pub cover: usize,
}

/// `labels[i]` is the printed number found on physical page `i + 1`; `sheet[i]` says the page
/// is a drawing sheet (marked as such, not by a number). Returns every page's number (found,
/// filled or cover) and the evidence.
pub fn fill(labels: &[Option<String>], sheet: &[bool]) -> (Vec<Option<PageNumber>>, Numbering) {
    let printed = |v: &[Option<String>]| -> Vec<Option<PageNumber>> {
        v.iter()
            .map(|l| l.clone().map(PageNumber::Printed))
            .collect()
    };
    // An inserted page (`1a`, between 1 and 2) does not count: the pages after it keep the
    // numbering's offset. `index[i]`: page i's place in the numbering.
    let mut index = Vec::with_capacity(labels.len());
    let mut skipped = 0i64;
    for (i, l) in labels.iter().enumerate() {
        index.push(i as i64 + 1 - skipped);
        if l.as_deref().is_some_and(inserted) {
            skipped += 1;
        }
    }
    let offsets: Vec<Option<i64>> = labels
        .iter()
        .zip(&index)
        .map(|(l, i)| Some(l.as_ref()?.parse::<i64>().ok()? - i))
        .collect();
    let mut counts: HashMap<i64, usize> = HashMap::new();
    for o in offsets.iter().flatten() {
        *counts.entry(*o).or_default() += 1;
    }
    let labelled = offsets.iter().flatten().count();
    // A short document (a 4-page paper) can't show 3 agreeing pages: 2 do. So do 2 when
    // every number found agrees (a faint scan: FR 2 276 260 A2's `6` and `10`, one page
    // behind the PDF's).
    let support = if labels.len() < 6 || counts.len() == 1 {
        2
    } else {
        MIN_SUPPORT
    };
    let best = counts
        .iter()
        .max_by_key(|&(o, n)| (*n, -o.abs()))
        .filter(|&(_, &n)| n >= support && 2 * n >= labelled);
    let Some((&offset, &support)) = best else {
        let labels = if labelled == 1 {
            unclashed(labels, sheet)
        } else {
            labels.to_vec()
        };
        return (printed(&labels), Numbering::default());
    };

    let mut out = labels.to_vec();
    let mut filled = 0;
    let mut active = true;
    for (i, o) in offsets.iter().enumerate() {
        match o {
            Some(o) => active = *o == offset,
            // An inserted page keeps its own number.
            None if labels[i].as_deref().is_some_and(inserted) => {}
            None if active => {
                let n = index[i] + offset;
                if n >= 1 {
                    out[i] = Some(n.to_string());
                    filled += 1;
                }
            }
            None => {}
        }
    }
    let mut out = printed(&out);
    let cover = out.iter().take_while(|l| l.is_none()).count();
    for (k, l) in out.iter_mut().take(cover).enumerate() {
        *l = Some(PageNumber::Cover(k + 1));
    }
    let numbering = Numbering {
        offset: Some(offset),
        support,
        filled,
        cover,
    };
    (out, numbering)
}

/// An inserted page's number: digits and one letter (`1a`, `12b`), or a page's second part
/// (`1 (part 2)`).
fn inserted(label: &str) -> bool {
    label.contains(" (part ")
        || label.len() >= 2
            && label.ends_with(|c: char| c.is_ascii_lowercase())
            && label[..label.len() - 1].chars().all(|c| c.is_ascii_digit())
}

/// Without a numbering, unnumbered pages (not drawing sheets) are marked with their physical
/// index. The only number found
/// on another page that equals one of those indexes would mark two pages alike (EP 0 112 169
/// A2: a handwritten `12` on physical page 13, page 12 unnumbered), so it is dropped and that
/// page is marked with its own index too. Several numbers found are kept, repeated or not: a
/// document numbering each part anew (TW: description and claims from 1) prints them so.
fn unclashed(labels: &[Option<String>], sheet: &[bool]) -> Vec<Option<String>> {
    let unnumbered: Vec<String> = labels
        .iter()
        .enumerate()
        .filter(|&(i, l)| l.is_none() && !sheet.get(i).copied().unwrap_or(false))
        .map(|(i, _)| (i + 1).to_string())
        .collect();
    labels
        .iter()
        .map(|l| l.clone().filter(|n| !unnumbered.contains(n)))
        .collect()
}

/// Column numbers OCR missed (EP, US: left column = 2 × page + constant). `left[i]` is the
/// left column number found on physical page `i + 1`; `eligible[i]` says the page is a
/// columnar text page. The most common constant (at least `MIN_SUPPORT` pages) fills
/// eligible pages up to one page after the last page with column numbers (later pages,
/// such as a search report, are not numbered columns). Returns the left numbers.
pub fn fill_columns(left: &[Option<u32>], eligible: &[bool]) -> Vec<Option<u32>> {
    let consts: Vec<Option<i64>> = left
        .iter()
        .enumerate()
        .map(|(i, l)| l.map(|l| l as i64 - 2 * (i as i64 + 1)))
        .collect();
    let mut counts: HashMap<i64, usize> = HashMap::new();
    for c in consts.iter().flatten() {
        *counts.entry(*c).or_default() += 1;
    }
    let Some((&k, _)) = counts
        .iter()
        .max_by_key(|&(c, n)| (*n, -c.abs()))
        .filter(|&(_, &n)| n >= MIN_SUPPORT)
    else {
        return left.to_vec();
    };
    let last = consts.iter().rposition(|c| *c == Some(k)).unwrap_or(0);
    left.iter()
        .enumerate()
        .map(|(i, l)| {
            let n = 2 * (i as i64 + 1) + k;
            match l {
                None if eligible[i] && i <= last + 1 && n >= 1 => Some(n as u32),
                _ => *l,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(v: &[Option<u32>]) -> Vec<Option<String>> {
        v.iter().map(|n| n.map(|n| n.to_string())).collect()
    }

    fn printed(v: &[Option<u32>]) -> Vec<Option<PageNumber>> {
        v.iter()
            .map(|n| n.map(|n| PageNumber::Printed(n.to_string())))
            .collect()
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
        let (mut out, n) = fill(&found, &[]);
        assert_eq!(n.offset, Some(-1));
        assert_eq!(n.support, 4);
        assert_eq!(n.cover, 1);
        assert_eq!(out.remove(0), Some(PageNumber::Cover(1)));
        assert_eq!(
            out,
            printed(&[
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
        let (out, n) = fill(&found, &[]);
        assert_eq!(n.offset, None);
        assert_eq!(out, printed(&[None, Some(9), None, Some(4)]));
    }

    #[test]
    fn a_lone_number_does_not_repeat_an_unnumbered_page() {
        // EP 0 112 169 A2: only `12` found, on physical page 13; page 12 is unnumbered and is
        // marked 12 by its index, so the `12` goes (both pages would read `page 12`).
        let mut v = vec![None; 17];
        v[12] = Some(12);
        let (out, n) = fill(&labels(&v), &[]);
        assert_eq!(n.offset, None);
        assert_eq!(out, printed(&[None; 17]));
        // A drawing sheet is not marked by its index: a number equal to it stays.
        let mut sheet = vec![false; 17];
        sheet[11] = true;
        let (out, _) = fill(&labels(&v), &sheet);
        assert_eq!(out, printed(&v));
    }

    #[test]
    fn two_agreeing_numbers_give_the_offset() {
        // FR 2 276 260 A2: `6` on physical page 7 and `10` on page 11, nothing else read.
        let mut v = vec![None; 12];
        v[6] = Some(6);
        v[10] = Some(10);
        let (out, n) = fill(&labels(&v), &[]);
        assert_eq!(n.offset, Some(-1));
        assert_eq!(out[0], Some(PageNumber::Cover(1)));
        assert_eq!(out[11], Some(PageNumber::Printed("11".into())));
    }

    #[test]
    fn several_numbers_without_an_offset_stay() {
        // TW: description and claims each numbered from 1, the cover unnumbered.
        let v = vec![
            None,
            None,
            Some(1),
            Some(2),
            None,
            None,
            Some(1),
            Some(2),
            None,
        ];
        let (out, n) = fill(&labels(&v), &[]);
        assert_eq!(n.offset, None);
        assert_eq!(out, printed(&v));
    }

    #[test]
    fn missing_column_numbers_follow_the_page() {
        // EP: page 28 (last body page) lost its numbers; pages 29–30 (search report, also
        // columnar) lie past the numbered pages and get none.
        let mut left: Vec<Option<u32>> = (1..=30u32).map(|p| (2 * p).checked_sub(3)).collect();
        left[0] = None; // front page
        left[27] = None;
        left[28] = None;
        left[29] = None;
        let mut eligible = vec![true; 30];
        eligible[0] = false;
        let out = fill_columns(&left, &eligible);
        assert_eq!(out[0], None);
        assert_eq!(out[27], Some(53));
        assert_eq!(out[28], None);
        assert_eq!(out[29], None);
    }

    #[test]
    fn leading_unnumbered_pages_are_cover_pages() {
        // US A1: front page and drawing sheets unnumbered, description from page 1.
        let found = labels(&[None, None, None, None, Some(2), Some(3), Some(4)]);
        let (out, n) = fill(&found, &[]);
        assert_eq!(n.offset, Some(-3));
        assert_eq!(
            out[..4],
            [
                Some(PageNumber::Cover(1)),
                Some(PageNumber::Cover(2)),
                Some(PageNumber::Cover(3)),
                Some(PageNumber::Printed("1".into()))
            ]
        );
        assert_eq!(out[0].as_ref().unwrap().marker(), "cover page 1");
    }

    #[test]
    fn an_inserted_page_does_not_shift_the_numbers_after_it() {
        // 1, 1a, 2, 3 …: the inserted page keeps its number, the others theirs.
        let found: Vec<Option<String>> = [
            None,
            Some("1a"),
            None,
            Some("3"),
            Some("4"),
            Some("5"),
            None,
        ]
        .iter()
        .map(|l| l.map(String::from))
        .collect();
        let (out, n) = fill(&found, &[]);
        let got: Vec<String> = out.iter().map(|l| l.as_ref().unwrap().marker()).collect();
        assert_eq!(
            got,
            [
                "page 1", "page 1a", "page 2", "page 3", "page 4", "page 5", "page 6"
            ]
        );
        assert_eq!(n.offset, Some(0));
    }
}
