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
pub mod pages;
pub mod paragraphs;
pub mod paranum;

use crate::pipeline::ocr::{Line, PageText, Paragraph, Word};

/// A text page needs at least this many lines of at least `TEXT_LINE_CHARS` characters
/// (characters, not words, so that CJK lines without spaces count);
/// other pages (drawings, ADR-0018) keep the OCR result unchanged.
const TEXT_LINES: usize = 8;
const TEXT_LINE_CHARS: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub lines: Vec<Line>,
    /// Continues the previous block (a paragraph broken by a column change).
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
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageLayout {
    pub width: u32,
    pub height: u32,
    /// Body text in reading order.
    pub body: Vec<Block>,
    /// Line numbers, headers and footers: kept in the PDF text layer, not in the text files.
    pub removed: Vec<Line>,
    /// The page number for the marker (ADR-0017, ADR-0027).
    pub page_label: Option<pages::PageNumber>,
    pub evidence: Evidence,
}

impl PageLayout {
    /// The text for the PDF layer: body in reading order, then the removed lines.
    pub fn to_page_text(&self) -> PageText {
        let mut paragraphs: Vec<Paragraph> = self
            .body
            .iter()
            .map(|b| Paragraph {
                lines: b.lines.clone(),
            })
            .collect();
        paragraphs.extend(self.removed.iter().map(|l| Paragraph {
            lines: vec![l.clone()],
        }));
        PageText {
            width: self.width,
            height: self.height,
            paragraphs,
        }
    }
}

/// Document-level pass over every page (`None`: not OCR'd), in physical order: fills page
/// numbers OCR missed from the common offset, marks the unnumbered leading pages of a
/// numbered document as cover pages, fills column numbers OCR missed, and repairs paragraph numbers that break the sequence (ADR-0019).
pub fn reconcile(pages: &mut [Option<&mut PageLayout>]) -> Reconciled {
    let repaired = repair_paragraph_numbers(pages);
    let found: Vec<Option<String>> = pages
        .iter()
        .map(|p| match p.as_ref()?.page_label.as_ref()? {
            pages::PageNumber::Printed(n) => Some(n.clone()),
            pages::PageNumber::Cover(_) => None,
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
    Reconciled {
        numbering,
        repaired,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reconciled {
    pub numbering: pages::Numbering,
    /// Paragraph numbers repaired: (as read, repaired).
    pub repaired: Vec<(String, String)>,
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
        page_label: None,
        evidence: ev,
    };
    if !ev.text_page {
        return passthrough(ev);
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
    let (hi, fi) = margins::find(&lines, h, min_gap);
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
    removed.extend(drop.iter().map(|&(b, l)| blocks[b][l].clone()));
    let blocks: Vec<Vec<Line>> = blocks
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

    // 3. Paragraphs.
    let (blocks, hanging) = paragraphs::attach_hanging(blocks);
    let blocks = paragraphs::merge_lone_numbers(blocks);
    let (blocks, splits) = paragraphs::split_at_numbers(blocks);
    let continues = paragraphs::continuations(&blocks, w, line_height, min_gap);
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
        page_label,
        evidence: ev,
    }
}
