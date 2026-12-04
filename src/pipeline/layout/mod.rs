//! Layout analysis on OCR word boxes (Phase 3; ADR-0011, ADR-0026, ADR-0027).
//!
//! Tesseract's own page segmentation gives blocks in reading order, including the two
//! columns. This module removes what isn't body text (line numbers, running headers and
//! footers), finds the printed page and column numbers, and fixes paragraph structure.
//! Every heuristic family lives in its own submodule as pure functions; `analyze`
//! returns the evidence it used, for logging and tuning.

pub mod digital;
pub mod linenum;
pub mod margins;
pub mod order;
pub mod pages;
pub mod paragraphs;
pub mod running;

use crate::pipeline::ocr::{Line, PageText, Paragraph, Word};
use crate::pipeline::patent::{drawings, paranum};
use std::collections::HashMap;

/// A text page needs at least this many lines of at least `TEXT_LINE_CHARS` characters
/// (characters, not words, so that CJK lines without spaces count);
/// other pages (drawings, ADR-0018) keep the OCR result unchanged.
const TEXT_LINES: usize = 8;
const TEXT_LINE_CHARS: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub lines: Vec<Line>,
    /// Continues the previous block (a paragraph broken by a column change), or, on a
    /// page's first block, the previous page's last block (set by `reconcile`).
    pub continues: bool,
    /// Printed column number of the column this block starts (US grants, EP).
    pub column_label: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Evidence {
    pub text_page: bool,
    /// Most lines lie within one half of the page (two columns).
    pub columnar: bool,
    /// Printed column numbers (left, right) assigned to this page.
    pub column_numbers: Option<[u32; 2]>,
    pub line_height: f32,
    pub line_numbers: Vec<linenum::Band>,
    pub header: Vec<String>,
    pub footer: Vec<String>,
    pub hanging_numbers: usize,
    pub number_splits: usize,
    pub continuations: usize,
    /// A line holds nothing but a figure label (`FIG. 1`): a drawing sheet if it sits next
    /// to one (ADR-0041).
    pub figure_line: bool,
    /// The scan was dithered and thickened before OCR (ADR-0038).
    pub dithered: bool,
    /// Clockwise degrees the scan was turned to read it upright (a landscape drawing
    /// sheet, ADR-0020): the output page gets that `/Rotate`.
    pub rotated: u32,
    /// Horizontal rules at least half the page wide: their y (pixels, top down). A rule
    /// recurring near the top or bottom separates a running header or footer (forms).
    pub hrules: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageLayout {
    pub width: u32,
    pub height: u32,
    /// Body text in reading order.
    pub body: Vec<Block>,
    /// Printed line numbers: kept in the PDF text layer, not in the text files.
    pub removed: Vec<Line>,
    /// Running header and footer lines, top to bottom (PDF layer only). Candidates per
    /// page; `reconcile` puts back into the body those that don't repeat across pages.
    pub header: Vec<Line>,
    pub footer: Vec<Line>,
    /// The page number for the marker (ADR-0017, ADR-0027).
    pub page_label: Option<pages::PageNumber>,
    pub evidence: Evidence,
    /// A drawing sheet: what the text files say instead of its words (ADR-0041).
    pub drawing: Option<drawings::Sheet>,
    /// The flowchart on the page as mermaid, if asked for and found (ADR-0042).
    /// Flowcharts and block diagrams as mermaid sources, each titled with its figure if
    /// known (ADR-0042, ADR-0068).
    pub flowcharts: Vec<String>,
    /// Ruled tables of a born-digital page (`pipeline::tables`).
    pub tables: Vec<crate::pipeline::content::tables::Table>,
}

impl PageLayout {
    /// The page's text for the PDF layer: the body in reading order, then the running lines
    /// and, with `line_numbers`, the printed line numbers (without: not text at all, so no
    /// viewer selects them with a passage, ADR-0107).
    pub fn to_page_text(&self, line_numbers: bool) -> PageText {
        let mut paragraphs: Vec<Paragraph> = self
            .body
            .iter()
            .map(|b| Paragraph {
                lines: b.lines.clone(),
            })
            .collect();
        paragraphs.extend(
            self.header
                .iter()
                .chain(&self.footer)
                .chain(self.removed.iter().filter(|_| line_numbers))
                .map(|l| Paragraph {
                    lines: vec![l.clone()],
                }),
        );
        PageText {
            width: self.width,
            height: self.height,
            paragraphs,
        }
    }
}

/// Document-level pass over every page (`None`: not OCR'd), in physical order: fills page
/// numbers OCR missed from the common offset, marks the unnumbered leading pages of a
/// numbered document as cover pages, fills column numbers OCR missed, repairs paragraph
/// numbers that break the sequence (ADR-0019), and marks a page's first block as
/// continuing the previous page's last paragraph (ADR-0032).
pub fn reconcile(pages: &mut [Option<&mut PageLayout>]) -> Reconciled {
    let restored = confirm_margins(pages);
    rule_margins(pages);
    running_lines(pages);
    let propagated = propagate_line_numbers(pages);
    let repaired = repair_paragraph_numbers(pages);
    let found: Vec<Option<String>> = pages
        .iter()
        .map(|p| match p.as_ref()?.page_label.as_ref()? {
            pages::PageNumber::Printed(n) => Some(n.clone()),
            pages::PageNumber::Cover(_) | pages::PageNumber::Drawing(_) => None,
        })
        .collect();
    let (labels, numbering) = pages::fill(&found);
    for (page, label) in pages.iter_mut().zip(labels) {
        if let Some(l) = page {
            l.page_label = label;
        }
    }
    let left: Vec<Option<u32>> = pages
        .iter()
        .map(|p| Some(p.as_ref()?.evidence.column_numbers?[0]))
        .collect();
    let eligible: Vec<bool> = pages
        .iter()
        .map(|p| {
            p.as_ref()
                .is_some_and(|l| l.evidence.text_page && l.evidence.columnar)
        })
        .collect();
    for (page, (found, filled)) in pages
        .iter_mut()
        .zip(left.iter().zip(pages::fill_columns(&left, &eligible)))
    {
        if let (Some(l), None, Some(n)) = (page, found, filled) {
            let w = l.width as f32;
            assign_columns(&mut l.body, [n, n + 1], w);
            l.evidence.column_numbers = Some([n, n + 1]);
        }
    }
    let page_continuations = join_pages(pages);
    join_unnumbered(pages);
    describe_drawings(pages);
    Reconciled {
        numbering,
        repaired,
        restored,
        propagated,
        page_continuations,
    }
}

/// Drawing sheets (ADR-0041): sheet labels filled along the sequence, each sheet labelled
/// `drawing sheet n/m`, and its reference numerals matched to the terms the text pages give
/// them. Words that recur on most sheets (a running header) are dropped from their words.
fn describe_drawings(pages: &mut [Option<&mut PageLayout>]) {
    // Figure letters OCR read as digits (`644` for `6AA`), from the document's labels.
    let labels: Vec<String> = pages
        .iter()
        .flatten()
        .filter_map(|l| l.drawing.as_ref())
        .flat_map(|s| {
            s.figures
                .iter()
                .cloned()
                .chain(s.parts.iter().map(|p| p.figure.clone()))
        })
        .collect();
    let fixed = drawings::repair_figure_letters(&labels);
    let map: HashMap<String, String> = labels
        .into_iter()
        .zip(fixed)
        .filter(|(a, b)| a != b)
        .collect();
    if !map.is_empty() {
        for s in pages
            .iter_mut()
            .flatten()
            .filter_map(|l| l.drawing.as_mut())
        {
            for f in s
                .figures
                .iter_mut()
                .chain(s.parts.iter_mut().map(|p| &mut p.figure))
            {
                if let Some(to) = map.get(f) {
                    *f = to.clone();
                }
            }
        }
    }
    // Drawing sheets come in runs: a page with a figure-only line next to a sheet is one too
    // (a sheet whose long box labels made it pass for a text page), and so is a page right
    // after a sheet whose printed number is the next sheet's (`19` after 18 sheets: its
    // label `19/48` was read as the page number).
    loop {
        let sheet = |p: &Option<&mut PageLayout>| p.as_ref().is_some_and(|l| l.drawing.is_some());
        let next_sheet = |i: usize| {
            let before = pages[..i].iter().filter(|p| sheet(p)).count();
            i > 0
                && sheet(&pages[i - 1])
                && pages[i].as_ref().is_some_and(|l| {
                    let lines: Vec<Line> = l.body.iter().flat_map(|b| b.lines.clone()).collect();
                    matches!(&l.page_label, Some(pages::PageNumber::Printed(n))
                        if n.parse::<usize>() == Ok(before + 1))
                        && drawings::short_lines(&lines)
                })
        };
        // A sheet label (`19/48`) in the page's header, next to a sheet: edrex prints
        // `DRAWING (07.04.2025) 19/48 → 20/48` on rotated sheets OCR can't read.
        let header_label = |i: usize| {
            ((i > 0 && sheet(&pages[i - 1])) || pages.get(i + 1).is_some_and(&sheet))
                && pages[i].as_ref().is_some_and(|l| {
                    // Not a text part's page (`CLAIMS (30.01.2026) 4 → 1/48`), nor a CN
                    // text section's (`说 明 书 4/4 页`: a page of the description; only
                    // `说明书附图 1/1 页` is the drawings').
                    let header: String = l
                        .header
                        .iter()
                        .flat_map(|h| &h.words)
                        .map(|w| w.text.as_str())
                        .collect();
                    let part =
                        l.header.iter().flat_map(|h| &h.words).any(|w| {
                            matches!(w.text.as_str(), "CLAIMS" | "DESCRIPTION" | "ABSTRACT")
                        }) || (header.contains('页') && !header.contains("附图"));
                    !part
                        && l.header.iter().flat_map(|h| &h.words).any(|w| {
                            // n ≤ m, m a sheet count: not `WO 2024/238178`.
                            w.text.split_once('/').is_some_and(|(a, b)| {
                                match (a.parse::<u32>(), b.parse::<u32>()) {
                                    (Ok(n), Ok(m)) => {
                                        (2..1000).contains(&m) && (1..=m).contains(&n)
                                    }
                                    _ => false,
                                }
                            })
                        })
                })
        };
        let joins: Vec<usize> = (0..pages.len())
            .filter(|&i| {
                pages[i].as_ref().is_some_and(|l| l.drawing.is_none())
                    && (next_sheet(i)
                        || header_label(i)
                        || pages[i].as_ref().is_some_and(|l| {
                            // A figure-only line on a text page (a figure list broken by
                            // OCR) makes no sheet: the lines must be short like labels.
                            let lines: Vec<Line> =
                                l.body.iter().flat_map(|b| b.lines.clone()).collect();
                            l.evidence.figure_line && drawings::short_lines(&lines)
                        }) && ((i > 0 && sheet(&pages[i - 1]))
                            || pages.get(i + 1).is_some_and(&sheet)))
            })
            .collect();
        if joins.is_empty() {
            break;
        }
        for i in joins {
            let Some(l) = pages[i].as_mut() else { continue };
            let lines: Vec<Line> = l
                .header
                .iter()
                .chain(l.body.iter().flat_map(|b| &b.lines))
                .chain(&l.footer)
                .chain(&l.removed)
                .cloned()
                .collect();
            let numbered = matches!(&l.page_label, Some(pages::PageNumber::Printed(_)))
                || !l.header.is_empty();
            l.drawing = drawings::sheet(&lines);
            if l.drawing.is_none() && numbered && !l.evidence.figure_line {
                // Joined by its number: a sheet even with nothing to describe.
                l.drawing = Some(drawings::Sheet::default());
            }
            if l.drawing.is_none() {
                l.evidence.figure_line = false; // no sheet after all: don't try again
            }
        }
    }
    // A lone "sheet" with neither a sheet label nor a figure label, no sheet beside it, is
    // a page with little text (an inserted page `1a` of an edrex file), not a drawing.
    let lone: Vec<usize> = (0..pages.len())
        .filter(|&i| {
            let sheet = |j: usize| {
                pages
                    .get(j)
                    .is_some_and(|p| p.as_ref().is_some_and(|l| l.drawing.is_some()))
            };
            pages[i].as_ref().is_some_and(|l| {
                l.drawing
                    .as_ref()
                    .is_some_and(|s| s.label.is_none() && s.figures.is_empty())
            }) && !(i > 0 && sheet(i - 1))
                && !sheet(i + 1)
        })
        .collect();
    for i in lone {
        if let Some(l) = pages[i].as_mut() {
            l.drawing = None;
        }
    }
    let texts: Vec<String> = pages
        .iter()
        .flatten()
        .filter(|l| l.drawing.is_none())
        .flat_map(|l| l.body.iter())
        .map(|b| b.lines.iter().map(Line::text).collect::<Vec<_>>().join(" "))
        .collect();
    let signs = drawings::reference_signs(&texts);
    // A sheet's words are kept if the description uses them: labels repeat its terms,
    // OCR noise from rotated or tiny lettering doesn't.
    let vocabulary: std::collections::HashSet<String> = texts
        .iter()
        .flat_map(|t| t.split_whitespace())
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .collect();
    let mut labels: Vec<Option<(u32, u32)>> = Vec::new();
    // On how many sheets each word and numeral occurs (running headers recur): upright
    // sheets only, as a turned sheet's header becomes a sideways strip OCR misses.
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut upright = 0;
    for l in pages.iter().flatten() {
        if let Some(s) = &l.drawing {
            labels.push(s.label);
            if l.evidence.rotated != 0 {
                continue;
            }
            upright += 1;
            let mut items: Vec<&String> = s.words.iter().chain(&s.numerals).collect();
            items.sort();
            items.dedup();
            for w in items {
                *counts.entry(w.clone()).or_default() += 1;
            }
        }
    }
    drawings::fill_labels(&mut labels);
    let sheets = labels.len();
    // No sheet numbered (born-digital EP sheets carry the page number only): count them.
    if labels.iter().all(Option::is_none) {
        let n = sheets as u32;
        labels = (1..=n).map(|k| Some((k, n))).collect();
    }
    let recurring = |w: &String| upright >= 3 && counts.get(w).copied().unwrap_or(0) * 2 > upright;
    let mut labels = labels.into_iter();
    for l in pages.iter_mut().flatten() {
        let Some(s) = l.drawing.as_mut() else {
            continue;
        };
        s.label = labels.next().flatten();
        // The page's printed number is no reference sign.
        if let Some(pages::PageNumber::Printed(p)) = &l.page_label {
            s.numerals.retain(|n| n != p);
        }
        s.numerals.retain(|n| !recurring(n));
        s.words.retain(|w| !recurring(w));
        // The figures' lists get the same cleaning (running headers, the page number,
        // words the description doesn't use).
        let page = match &l.page_label {
            Some(pages::PageNumber::Printed(p)) => Some(p.clone()),
            _ => None,
        };
        for part in &mut s.parts {
            part.numerals
                .retain(|n| !recurring(n) && Some(n) != page.as_ref());
            part.words.retain(|w| !recurring(w));
            if !vocabulary.is_empty() {
                part.words
                    .retain(|w| vocabulary.contains(&w.to_lowercase()));
            }
        }
        s.legend = s
            .numerals
            .iter()
            .filter_map(|n| signs.get(n).map(|t| (n.clone(), t.clone())))
            .collect();
        if !vocabulary.is_empty() {
            s.words.retain(|w| vocabulary.contains(&w.to_lowercase()));
        }
        l.page_label = Some(pages::PageNumber::Drawing(s.label));
    }
}

/// In a document that numbers its paragraphs (`[0012]`: at least 10 blocks and 30% of all
/// start with a number), a block that starts without one continues the paragraph before —
/// OCR breaks double-spaced paragraphs at wide gaps — unless it is a claim (`12.`), an item
/// (`(a)`, a bracket), or a heading (one line of at most eight words, no final full stop).
/// Drawing sheets are left alone. Returns how many blocks were joined.
fn join_unnumbered(pages: &mut [Option<&mut PageLayout>]) -> usize {
    let first_word = |b: &Block| {
        b.lines
            .first()
            .and_then(|l| l.words.first())
            .map(|w| w.text.clone())
    };
    let text_blocks = || {
        pages
            .iter()
            .flatten()
            .filter(|l| l.drawing.is_none())
            .flat_map(|l| l.body.iter())
    };
    let all = text_blocks().count();
    let numbered = text_blocks()
        .filter(|b| first_word(b).is_some_and(|w| paranum::is_paragraph_number(&w)))
        .count();
    if numbered < 10 || 10 * numbered < 3 * all {
        return 0;
    }
    let mut joined = 0;
    let mut seen_number = false;
    for l in pages.iter_mut().flatten().filter(|l| l.drawing.is_none()) {
        for b in &mut l.body {
            let Some(w) = first_word(b) else { continue };
            if paranum::is_paragraph_number(&w) {
                seen_number = true;
                continue;
            }
            let item = w.starts_with(['(', '[', '【']) || w.ends_with(')');
            let text: String = b.lines.iter().map(Line::text).collect::<Vec<_>>().join(" ");
            // `3.`, or a CJK claim (`3.根据权利要求2…`, `1 .一种…`).
            let claim = (w.trim_end_matches('.').chars().all(|c| c.is_ascii_digit())
                && w.ends_with('.'))
                || crate::pipeline::patent::claims::leading_number(&text).is_some();
            let heading = b.lines.len() == 1
                && text.split_whitespace().count() <= 8
                && !text.trim_end().ends_with(['.', ',', ';', ':']);
            if seen_number && !b.continues && !claim && !item && !heading {
                b.continues = true;
                joined += 1;
            }
        }
    }
    joined
}

/// Sets `continues` on the first body block of each text page that carries on the last
/// paragraph of the text page before (`paragraphs::continues_page`); returns how many.
fn join_pages(pages: &mut [Option<&mut PageLayout>]) -> usize {
    let mut n = 0;
    for i in 1..pages.len() {
        let (before, after) = pages.split_at_mut(i);
        let (Some(prev), Some(next)) = (&before[i - 1], &mut after[0]) else {
            continue;
        };
        // Drawing sheets and other non-text pages never continue or get continued; a
        // short page that is no drawing sheet (a description's last page) may continue the
        // text page before (CN_110262743_B: `不同功能。` ends [0365]).
        if !(prev.evidence.text_page
            && (next.evidence.text_page
                || (next.drawing.is_none() && next.evidence.number_splits > 0)))
        {
            continue;
        }
        // The page's first paragraph: its first block and the blocks continuing it. One
        // that starts with a claim never continues the page before (KR: `명 세 서` `청구범위`
        // `청구항 1` as blocks of their own above the claim's text).
        let opening: Vec<String> = next
            .body
            .iter()
            .enumerate()
            .take_while(|(k, b)| *k == 0 || b.continues)
            .take(4)
            .flat_map(|(_, b)| b.lines.iter().map(Line::text))
            .collect();
        if crate::pipeline::patent::claims::leading_number(&opening.join(" ")).is_some() {
            continue;
        }
        let (Some(last), Some(first)) = (prev.body.last(), next.body.first_mut()) else {
            continue;
        };
        if paragraphs::continues_page(&last.lines, &first.lines) {
            first.continues = true;
            n += 1;
        }
    }
    n
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reconciled {
    pub numbering: pages::Numbering,
    /// Paragraph numbers repaired: (as read, repaired).
    pub repaired: Vec<(String, String)>,
    /// Header/footer candidates put back into the body (they don't repeat across pages).
    pub restored: Vec<String>,
    /// Line numbers removed on pages without a band of their own, by the document's
    /// recurring line-number column.
    pub propagated: usize,
    /// Pages whose first paragraph continues the previous page's last one.
    pub page_continuations: usize,
}

/// A band must recur on this many pages to be applied to pages without one.
const BAND_PAGES: usize = 3;

/// Applies the document's recurring line-number columns (`linenum::recurring`) to text
/// pages that have no band there: line-number values in that column are removed.
fn propagate_line_numbers(pages: &mut [Option<&mut PageLayout>]) -> usize {
    let bands: Vec<Vec<(f32, f32)>> = pages
        .iter()
        .flatten()
        .map(|l| {
            l.evidence
                .line_numbers
                .iter()
                .map(|b| (b.x0, b.x1))
                .collect()
        })
        .collect();
    let tolerance = pages
        .iter()
        .flatten()
        .map(|l| l.evidence.line_height)
        .fold(0.0f32, f32::max);
    let columns = linenum::recurring(&bands, BAND_PAGES, tolerance);
    let mut count = 0;
    for l in pages.iter_mut().flatten().filter(|l| l.evidence.text_page) {
        let tol = 0.5 * l.evidence.line_height;
        let own: Vec<(f32, f32)> = l
            .evidence
            .line_numbers
            .iter()
            .map(|b| (b.x0, b.x1))
            .collect();
        let missing: Vec<(f32, f32)> = columns
            .iter()
            .copied()
            .filter(|&(x0, x1)| !own.iter().any(|&(a, b)| a < x1 + tol && b > x0 - tol))
            .collect();
        if missing.is_empty() {
            continue;
        }
        let in_column = |w: &Word| {
            linenum::value(w).is_some()
                && missing
                    .iter()
                    .any(|&(x0, x1)| w.x0 >= x0 - tol && w.x1 <= x1 + tol)
        };
        let mut removed = Vec::new();
        for b in &mut l.body {
            for line in &mut b.lines {
                let (gone, kept): (Vec<Word>, Vec<Word>) =
                    line.words.drain(..).partition(|w| in_column(w));
                line.words = kept;
                if !gone.is_empty() {
                    count += gone.len();
                    removed.push(Line { words: gone });
                }
            }
            b.lines.retain(|line| !line.words.is_empty());
        }
        l.body.retain(|b| !b.lines.is_empty());
        l.removed.extend(removed);
    }
    count
}

/// Running headers and footers set off by a horizontal rule (forms, legal and
/// administrative documents: several lines, often noisy OCR): a rule in the top (bottom)
/// 15% of the page that recurs at about the same height (±2% of the page) on at least
/// two pages and 40% of them is the header's (footer's) border; on those pages every body
/// line above (below) it is header (footer).
fn rule_margins(pages: &mut [Option<&mut PageLayout>]) {
    let n = pages.iter().flatten().count();
    for top in [true, false] {
        // Per page: its rules within the quarter.
        let near: Vec<Vec<f32>> = pages
            .iter()
            .map(|p| {
                p.as_ref().map_or(Vec::new(), |l| {
                    let h = l.height as f32;
                    l.evidence
                        .hrules
                        .iter()
                        .copied()
                        .filter(|&y| if top { y < 0.15 * h } else { y > 0.85 * h })
                        .collect()
                })
            })
            .collect();
        let tol = |p: &PageLayout| 0.02 * p.height as f32;
        // The height the most pages share a rule at (other rules on a page are underlines
        // or tables).
        let support = |y: f32| {
            pages
                .iter()
                .zip(&near)
                .filter(|(p, ys)| {
                    p.as_ref()
                        .is_some_and(|l| ys.iter().any(|&r| (r - y).abs() <= tol(l)))
                })
                .count()
        };
        let Some((median, agree)) = near
            .iter()
            .flatten()
            .map(|&y| (y, support(y)))
            .max_by_key(|&(_, n)| n)
        else {
            continue;
        };
        if agree < 2 || 5 * agree < 2 * n {
            continue;
        }
        let rule: Vec<Option<f32>> = pages
            .iter()
            .zip(&near)
            .map(|(p, ys)| {
                let l = p.as_ref()?;
                ys.iter().copied().find(|&r| (r - median).abs() <= tol(l))
            })
            .collect();
        // What lies beyond each page's rule must recur too: at least one word (3+ letters)
        // shared with another page's zone — a form header or running title does, a page
        // that merely has a rule there (a thesis's `Abstract` heading over a rule) doesn't.
        let beyond = |l: &PageLayout, y: f32| -> std::collections::HashSet<String> {
            l.body
                .iter()
                .flat_map(|b| &b.lines)
                .filter(|line| {
                    let (_, y0, _, y1) = digital::extent(line);
                    if top { y1 <= y + 5.0 } else { y0 >= y - 5.0 }
                })
                .flat_map(|line| line.words.iter())
                .map(|w| w.text.to_lowercase())
                .filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 3)
                .collect()
        };
        let zones: Vec<std::collections::HashSet<String>> = pages
            .iter()
            .zip(&rule)
            .map(|(p, r)| {
                p.as_ref()
                    .zip(*r)
                    .map(|(l, y)| beyond(l, y))
                    .unwrap_or_default()
            })
            .collect();
        // Half or more of the zone's words recur in another page's zone (a form's title
        // block on its first page, over the same rule, mostly doesn't).
        let recurs = |i: usize| {
            let shared = zones[i]
                .iter()
                .filter(|w| {
                    zones
                        .iter()
                        .enumerate()
                        .any(|(j, z)| j != i && z.contains(*w))
                })
                .count();
            shared > 0 && 2 * shared >= zones[i].len()
        };
        // A header or footer is thin: at most 8 lines beyond the rule (a form's box line
        // with citations below it is no footer border).
        let thin = |l: &PageLayout, y: f32| {
            l.body
                .iter()
                .flat_map(|b| &b.lines)
                .filter(|line| {
                    let (_, y0, _, y1) = digital::extent(line);
                    if top { y1 <= y + 5.0 } else { y0 >= y - 5.0 }
                })
                .count()
                <= 8
        };
        for (i, (page, r)) in pages.iter_mut().zip(&rule).enumerate() {
            let (Some(l), Some(y)) = (page.as_mut(), *r) else {
                continue;
            };
            if (y - median).abs() > tol(l) || !recurs(i) || !thin(l, y) {
                continue;
            }
            let mut moved: Vec<Line> = Vec::new();
            for b in &mut l.body {
                let (go, keep): (Vec<Line>, Vec<Line>) = b.lines.drain(..).partition(|line| {
                    let (_, y0, _, y1) = digital::extent(line);
                    if top { y1 <= y + 5.0 } else { y0 >= y - 5.0 }
                });
                b.lines = keep;
                moved.extend(go);
            }
            l.body.retain(|b| !b.lines.is_empty());
            if top {
                l.header.extend(moved);
            } else {
                l.footer.extend(moved);
            }
        }
    }
}

/// Whether line `i` of a block is part of a paragraph running on rather than a running line:
/// at the top, a line with words, at least half as wide as the block's next line, which
/// follows at normal line spacing and starts in lowercase (the sentence goes on); at the bottom, the line itself starts in lowercase right under the
/// block's line before it.
fn runs_on(lines: &[Line], i: usize, top: bool) -> bool {
    let extent = |l: &Line| {
        let y0 = l.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
        let y1 = l.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
        (y0, y1)
    };
    // Starts with a lowercase word of two letters or more (a stray mark read as `o` is none).
    let lower = |l: &Line| {
        l.words.first().is_some_and(|w| {
            let letters: Vec<char> = w.text.chars().filter(|c| c.is_alphabetic()).collect();
            letters.len() >= 2 && letters[0].is_lowercase()
        })
    };
    let close = |upper: &Line, under: &Line| {
        let (a0, a1) = extent(upper);
        let (b0, _) = extent(under);
        b0 - a1 < (a1 - a0).max(1.0)
    };
    // A paragraph's line has words and runs across the column; a page number (`59`) or a
    // short header above a sentence continued from the previous page doesn't.
    let width = |l: &Line| {
        let x0 = l.words.iter().map(|w| w.x0).fold(f32::MAX, f32::min);
        let x1 = l.words.iter().map(|w| w.x1).fold(f32::MIN, f32::max);
        (x1 - x0).max(0.0)
    };
    let wordy = |l: &Line| l.text().chars().filter(|c| c.is_alphabetic()).count() >= 3;
    if top {
        lines.get(i + 1).is_some_and(|next| {
            lower(next)
                && close(&lines[i], next)
                && wordy(&lines[i])
                && width(&lines[i]) * 2.0 >= width(next)
        })
    } else {
        i > 0 && lower(&lines[i]) && close(&lines[i - 1], &lines[i])
    }
}

/// Share of the page height, at the top and the bottom, where running lines are looked for.
const RUNNING_BAND: f32 = 0.15;

/// Running headers and footers the per-page margin search misses (NPL, `running`): of each
/// page's two topmost and two bottommost body lines inside the bands, those whose text
/// (digits masked) recurs on enough pages move to the header or footer. Then pages without
/// a page number get one from their header/footer lines, if those numbers form a sequence.
/// A line must have letters or be only digits (`[0012]` alone is a paragraph number).
fn running_lines(pages: &mut [Option<&mut PageLayout>]) {
    let n = pages.iter().flatten().count();
    // Per page: (block, line, top?) of the candidates, and their keys.
    let candidates: Vec<Vec<(usize, usize, bool, String)>> = pages
        .iter()
        .map(|p| {
            let Some(l) = p else { return Vec::new() };
            let h = l.height as f32;
            let mut lines: Vec<(usize, usize, f32, f32)> = l
                .body
                .iter()
                .enumerate()
                .flat_map(|(b, block)| {
                    block.lines.iter().enumerate().filter_map(move |(i, line)| {
                        let y0 = line.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
                        let y1 = line.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
                        (y0 <= y1).then_some((b, i, y0, y1))
                    })
                })
                .collect();
            lines.sort_by(|a, b| a.2.total_cmp(&b.2));
            let top = lines.iter().take(2).filter(|c| c.3 <= RUNNING_BAND * h);
            let bottom = lines
                .iter()
                .rev()
                .take(2)
                .filter(|c| c.2 >= (1.0 - RUNNING_BAND) * h);
            top.map(|c| (c.0, c.1, true))
                .chain(bottom.map(|c| (c.0, c.1, false)))
                // A claim label is no running line, though `청구항 ##` recurs at the top
                // of claims pages (KR).
                .filter(|&(b, i, _)| {
                    crate::pipeline::patent::claims::leading_number(&l.body[b].lines[i].text())
                        .is_none()
                })
                // Nor a line of a paragraph running on: a page beginning `With reference to
                // the first aspect, in some implementations of the first aspect, the` three
                // times lost that line from the paragraph (owner's review, EP description).
                .filter(|&(b, i, t)| !runs_on(&l.body[b].lines, i, t))
                .map(|(b, i, t)| (b, i, t, running::key(&l.body[b].lines[i].text())))
                .filter(|(.., k)| {
                    k.chars().filter(|c| c.is_alphabetic()).count() >= 3
                        || !k.is_empty() && k.chars().all(|c| c == '#')
                        // An application or file number (`24943010.9` under the header of
                        // each page of an EP translation: it ran into the first body line and
                        // broke paragraphs across pages; owner, EP 24943010 description).
                        || k.chars().filter(|&c| c == '#').count() >= 6
                            && k.chars().all(|c| "#.,/- ".contains(c))
                })
                .collect()
        })
        .collect();
    // Pages with a similar candidate, per key.
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (.., k) in candidates.iter().flatten() {
        seen.entry(k.as_str()).or_insert_with(|| {
            candidates
                .iter()
                .filter(|cs| cs.iter().any(|(.., o)| running::similar(k, o)))
                .count()
        });
    }
    let need = running::needed(n);
    for (page, cs) in pages.iter_mut().zip(&candidates) {
        let Some(l) = page else { continue };
        let mut moved: Vec<(usize, usize, bool)> = cs
            .iter()
            .filter(|(.., k)| seen[k.as_str()] >= need)
            .map(|&(b, i, t, _)| (b, i, t))
            .collect();
        // Remove from the end so indices stay valid.
        moved.sort_by_key(|m| std::cmp::Reverse((m.0, m.1)));
        moved.dedup_by_key(|m| (m.0, m.1));
        let (mut top, mut bottom) = (Vec::new(), Vec::new());
        for (b, i, t) in moved {
            let line = l.body[b].lines.remove(i);
            if t { top.push(line) } else { bottom.push(line) }
        }
        top.reverse();
        l.header.extend(top);
        bottom.reverse();
        l.footer.extend(bottom);
        l.body.retain(|b| !b.lines.is_empty());
    }
    // Page numbers from the running lines, where none was found.
    let found: Vec<Option<u32>> = pages
        .iter()
        .map(|p| {
            let l = p.as_ref()?;
            if l.page_label.is_some() {
                return None;
            }
            l.footer
                .iter()
                .chain(&l.header)
                .find_map(|line| running::edge_number(&line.text()))
        })
        .collect();
    for (page, n) in pages.iter_mut().zip(running::sequence(&found)) {
        if let (Some(l), Some(n)) = (page, n) {
            l.page_label = Some(pages::PageNumber::Printed(n.to_string()));
        }
    }
}

/// Keeps header/footer candidates that repeat across pages (`margins::repeated`) and puts
/// the others back into the body: header lines first, footer lines last.
fn confirm_margins(pages: &mut [Option<&mut PageLayout>]) -> Vec<String> {
    let candidates: Vec<Vec<String>> = pages
        .iter()
        .flatten()
        .map(|l| l.header.iter().chain(&l.footer).map(Line::text).collect())
        .collect();
    let keep = margins::repeated(&candidates);
    let mut restored = Vec::new();
    for (l, keep) in pages.iter_mut().flatten().zip(keep) {
        let n_header = l.header.len();
        let (mut top, mut bottom) = (Vec::new(), Vec::new());
        let header = std::mem::take(&mut l.header);
        let footer = std::mem::take(&mut l.footer);
        for (i, line) in header.into_iter().chain(footer).enumerate() {
            let is_header = i < n_header;
            match (keep[i], is_header) {
                (true, true) => l.header.push(line),
                (true, false) => l.footer.push(line),
                (false, h) => {
                    restored.push(line.text());
                    let block = Block {
                        lines: vec![line],
                        continues: false,
                        column_label: None,
                    };
                    if h {
                        top.push(block)
                    } else {
                        bottom.push(block)
                    }
                }
            }
        }
        if !top.is_empty() {
            top.append(&mut l.body);
            l.body = top;
        }
        l.body.append(&mut bottom);
    }
    restored
}

fn repair_paragraph_numbers(pages: &mut [Option<&mut PageLayout>]) -> Vec<(String, String)> {
    let mut words: Vec<&mut Word> = pages
        .iter_mut()
        .flatten()
        .flat_map(|l| l.body.iter_mut())
        .filter_map(|b| b.lines.first_mut()?.words.first_mut())
        .filter(|w| paranum::is_paragraph_number(&w.text))
        .collect();
    let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    let fixes = paranum::repair_sequence(&texts);
    let mut out = Vec::new();
    for (i, fixed) in fixes {
        out.push((std::mem::replace(&mut words[i].text, fixed.clone()), fixed));
    }
    out
}

/// Puts the column numbers on the first block of each column.
fn assign_columns(body: &mut [Block], [left, right]: [u32; 2], page_width: f32) {
    let starts_left = |b: &Block| b.lines[0].words[0].x0 < page_width / 2.0;
    if let Some(b) = body.iter_mut().find(|b| starts_left(b)) {
        b.column_label = Some(left);
    }
    if let Some(b) = body.iter_mut().find(|b| !starts_left(b)) {
        b.column_label = Some(right);
    }
}

fn line_top(l: &Line) -> f32 {
    l.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min)
}

fn line_bottom(l: &Line) -> f32 {
    l.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max)
}

fn median(mut v: Vec<f32>) -> Option<f32> {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied()
}

pub fn analyze(page: &PageText) -> PageLayout {
    let (w, h) = (page.width as f32, page.height as f32);
    let all_lines = || page.paragraphs.iter().flat_map(|p| &p.lines);
    let line_height = median(
        all_lines()
            .filter(|l| l.words.len() >= 3)
            .flat_map(|l| l.words.iter().map(|w| w.y1 - w.y0))
            .collect(),
    )
    .unwrap_or(30.0);
    let mut ev = Evidence {
        line_height,
        text_page: all_lines()
            .filter(|l| {
                l.words
                    .iter()
                    .map(|w| w.text.chars().count())
                    .sum::<usize>()
                    >= TEXT_LINE_CHARS
            })
            .count()
            >= TEXT_LINES,
        ..Default::default()
    };
    let passthrough = |ev: Evidence| PageLayout {
        width: page.width,
        height: page.height,
        body: page
            .paragraphs
            .iter()
            .map(|p| Block {
                lines: p.lines.clone(),
                continues: false,
                column_label: None,
            })
            .collect(),
        removed: Vec::new(),
        header: Vec::new(),
        footer: Vec::new(),
        page_label: None,
        evidence: ev,
        drawing: None,
        flowcharts: Vec::new(),
        tables: Vec::new(),
    };
    let lines: Vec<Line> = all_lines().cloned().collect();
    ev.figure_line = drawings::has_figure_line(&lines);
    if !ev.text_page {
        let drawing = drawings::sheet(&lines);
        let mut out = passthrough(ev);
        // A short page that is no drawing sheet (the last page of the claims, a few lines)
        // is still split at claim and paragraph numbers (TW: `風格。` `【請求項39】…` in
        // one OCR paragraph).
        if drawing.is_none() {
            let blocks: Vec<Vec<Line>> = out.body.iter().map(|b| b.lines.clone()).collect();
            let (blocks, splits) = paragraphs::split_at_numbers(blocks);
            out.evidence.number_splits = splits;
            out.body = blocks
                .into_iter()
                .map(|lines| Block {
                    lines,
                    continues: false,
                    column_label: None,
                })
                .collect();
        }
        return PageLayout { drawing, ..out };
    }
    if drawings::is_sheet_page(&lines) {
        return PageLayout {
            drawing: drawings::sheet(&lines),
            ..passthrough(ev)
        };
    }

    // 1. Line numbers.
    let tol = 0.5 * line_height;
    let words: Vec<Word> = all_lines().flat_map(|l| l.words.clone()).collect();
    ev.line_numbers = linenum::find(&words, tol);
    let mut removed: Vec<Line> = Vec::new();
    let mut blocks: Vec<Vec<Line>> = Vec::new();
    for p in &page.paragraphs {
        let mut block = Vec::new();
        for l in &p.lines {
            let (gone, kept): (Vec<Word>, Vec<Word>) = l
                .words
                .iter()
                .cloned()
                .partition(|w| linenum::in_band(w, &ev.line_numbers, tol));
            if !gone.is_empty() {
                removed.push(Line { words: gone });
            }
            if !kept.is_empty() {
                block.push(Line { words: kept });
            }
        }
        if !block.is_empty() {
            blocks.push(block);
        }
    }

    // 2. Headers and footers.
    let flat: Vec<(usize, usize)> = blocks
        .iter()
        .enumerate()
        .flat_map(|(b, ls)| (0..ls.len()).map(move |l| (b, l)))
        .collect();
    let lines: Vec<Line> = flat.iter().map(|&(b, l)| blocks[b][l].clone()).collect();
    // A header gap must clearly exceed the normal gap between lines of a block.
    let gaps: Vec<f32> = blocks
        .iter()
        .flat_map(|b| b.windows(2))
        .map(|p| line_top(&p[1]) - line_bottom(&p[0]))
        .collect();
    // Born-digital line boxes include the line spacing, so their gaps are ≤ 0.
    let normal_gap = median(gaps).map_or(line_height, |g| g.max(0.0));
    let min_gap = (1.5 * normal_gap).max(0.3 * line_height);
    // For joining lines into paragraphs, also the median gap between consecutive lines in
    // reading order (jumps left out): on double-spaced pages whose lines were grouped by
    // position (overlay pages, ADR-0037) most blocks are single lines, and the few
    // multi-line ones (edits squeezed in) have unusually small gaps.
    let line_gaps: Vec<f32> = lines
        .windows(2)
        .map(|p| line_top(&p[1]) - line_bottom(&p[0]))
        .filter(|g| g.abs() < 3.0 * line_height)
        .collect();
    let line_gap = median(line_gaps).map_or(0.0, |g| g.max(0.0));
    let join_gap = (1.5 * normal_gap.max(line_gap)).max(0.3 * line_height);
    let (mut hi, mut fi) = margins::find(&lines, w, h, min_gap);
    // A claim label is never page furniture: the header (top down) stops above one, the
    // footer (bottom up) below one (KR: `청구항 12` `제1항에 있어서,` under the running header,
    // `청구항 22` above the page number).
    for side in [&mut hi, &mut fi] {
        if let Some(k) = side.iter().position(|&i| {
            crate::pipeline::patent::claims::leading_number(&lines[i].text()).is_some()
        }) {
            side.truncate(k);
        }
    }
    let header: Vec<&Line> = hi.iter().map(|&i| &lines[i]).collect();
    let footer: Vec<&Line> = fi.iter().map(|&i| &lines[i]).collect();
    let page_label =
        margins::page_label(&footer, &header, w, line_height).map(pages::PageNumber::Printed);
    // Column markers wherever columns are numbered, with or without page numbers (owner).
    let column_labels = margins::column_labels(&header, w, line_height);
    ev.header = header.iter().map(|l| l.text()).collect();
    ev.footer = footer.iter().map(|l| l.text()).collect();
    let drop: std::collections::HashSet<(usize, usize)> =
        hi.iter().chain(&fi).map(|&i| flat[i]).collect();
    let mut header_lines: Vec<Line> = hi.iter().map(|&i| lines[i].clone()).collect();
    let mut footer_lines: Vec<Line> = fi.iter().rev().map(|&i| lines[i].clone()).collect();
    let mut blocks: Vec<Vec<Line>> = blocks
        .into_iter()
        .enumerate()
        .map(|(b, ls)| {
            ls.into_iter()
                .enumerate()
                .filter(|(l, _)| !drop.contains(&(b, *l)))
                .map(|(_, l)| l)
                .collect::<Vec<_>>()
        })
        .filter(|ls| !ls.is_empty())
        .collect();
    // A page number just above the text.
    if margins::furniture_head(&blocks, w) {
        let line = blocks[0].remove(0);
        ev.header.push(line.text());
        header_lines.push(line);
        blocks.retain(|b| !b.is_empty());
    }
    // Page numbers right after the text of a short page, or with their digit missed.
    let furniture = margins::furniture_tail(&blocks);
    for b in blocks.split_off(blocks.len() - furniture) {
        footer_lines.extend(b);
        ev.footer
            .push(footer_lines.last().map(|l| l.text()).unwrap_or_default());
    }

    // 3. Paragraphs.
    let (blocks, hanging) = paragraphs::attach_hanging(blocks);
    let blocks = paragraphs::merge_lone_numbers(blocks);
    let (blocks, splits) = paragraphs::split_at_numbers(blocks);
    let continues = paragraphs::continuations(&blocks, w, line_height, join_gap);
    ev.hanging_numbers = hanging;
    ev.number_splits = splits;
    ev.continuations = continues.iter().filter(|&&c| c).count();

    // 4. Column labels go on the first block of each column.
    let mut body: Vec<Block> = blocks
        .into_iter()
        .zip(continues)
        .map(|(lines, continues)| Block {
            lines,
            continues,
            column_label: None,
        })
        .collect();
    ev.columnar =
        paragraphs::columnar(&body.iter().map(|b| b.lines.clone()).collect::<Vec<_>>(), w);
    if let Some(numbers) = column_labels.filter(|_| ev.columnar) {
        assign_columns(&mut body, numbers, w);
        ev.column_numbers = Some(numbers);
    }

    PageLayout {
        width: page.width,
        height: page.height,
        body,
        removed,
        header: header_lines,
        footer: footer_lines,
        page_label,
        evidence: ev,
        drawing: None,
        flowcharts: Vec::new(),
        tables: Vec::new(),
    }
}
