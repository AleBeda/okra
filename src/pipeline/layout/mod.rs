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
use crate::pipeline::repair::signs;
use std::collections::HashMap;

/// A text page needs at least this many lines of at least `TEXT_LINE_CHARS` characters
/// (characters, not words, so that CJK lines without spaces count);
/// other pages (drawings, ADR-0018) keep the OCR result unchanged.
pub(crate) const TEXT_LINES: usize = 8;
pub(crate) const TEXT_LINE_CHARS: usize = 20;

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct Block {
    pub lines: Vec<Line>,
    /// Continues the previous block (a paragraph broken by a column change), or, on a
    /// page's first block, the previous page's last block (set by `reconcile`).
    pub continues: bool,
    /// Printed column number of the column this block starts (US grants, EP).
    pub column_label: Option<u32>,
    /// A row of a sequence listing (`content::sequences`), written verbatim.
    pub listing: bool,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Evidence {
    pub text_page: bool,
    /// A page of a sequence listing (`content::sequences`): its words in rows, a block.
    pub sequence_listing: bool,
    /// Laid out from the PDF's own text (born-digital), not from OCR.
    pub born_digital: bool,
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
    /// Tesseract read the scan with low confidence (`ocr::reread`).
    pub low_confidence: bool,
    /// The office form number printed on the page (`EPO Form 2906`): an office or party
    /// page (`patent::forms`).
    pub form: Option<String>,
    /// Read again with PaddleOCR (`--preset accurate`): whether its reading was kept.
    pub reread: Option<bool>,
    /// Clockwise degrees the scan was turned to read it upright (a landscape drawing
    /// sheet, ADR-0020): the output page gets that `/Rotate`, one with text of its own only
    /// with `turn_sheets` (ADR-0160).
    pub rotated: u32,
    /// Horizontal rules at least half the page wide: their y (pixels, top down). A rule
    /// recurring near the top or bottom separates a running header or footer (forms).
    pub hrules: Vec<f32>,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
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
    /// Chemical structures drawn on a scanned page (`content::chem`, PLAN 12): written as a
    /// `[[chemical structure]]` marker in place of their OCR'd words.
    pub structures: Vec<crate::pipeline::content::chem::Structure>,
    /// Lone display formulas of a scanned page read as LaTeX (`--latex`, `content::latex`):
    /// each region's box and its reading, matched to the formula marker by the writer.
    #[serde(default)]
    pub formulas: Vec<crate::pipeline::content::latex::Read>,
    /// Display formulas set as pictures on a born-digital page (`content::formulas::pictures`,
    /// PLAN 53): a formula marker where each stands.
    #[serde(default)]
    pub pictures: Vec<crate::pipeline::content::formulas::Picture>,
}

impl PageLayout {
    /// The blocks of text, not a sequence listing's rows: on a listing's last page where
    /// the claims begin (`sequences::claims_cut`), those after its rows.
    pub fn text_blocks(&self) -> impl Iterator<Item = &Block> {
        self.body.iter().filter(|b| !b.listing)
    }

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
            confidence: None,
            width: self.width,
            height: self.height,
            paragraphs,
        }
    }
}

/// Words of text without a word about drawings from which a publication has none.
const NO_DRAWINGS_WORDS: usize = 1000;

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
    let sheet: Vec<bool> = pages
        .iter()
        .map(|p| p.as_ref().is_some_and(|l| l.drawing.is_some()))
        .collect();
    let (labels, numbering) = pages::fill(&found, &sheet);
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

/// All the lines read on a page, wherever the layout put them.
fn every_line(l: &PageLayout) -> Vec<Line> {
    l.header
        .iter()
        .chain(l.body.iter().flat_map(|b| &b.lines))
        .chain(&l.footer)
        .chain(&l.removed)
        .cloned()
        .collect()
}

/// Sets the sheets' numbers right, and makes sheets of the pages between two numbered sheets
/// that are exactly the sheets missing between them (`23/27`, a page of text, `25/27`: a
/// screen's picture full of words, or a sideways sheet read as garbage).
fn settle_sheets(pages: &mut [Option<&mut PageLayout>]) {
    /// Characters from which such a page is a listing printed on the drawing sheets (a JSON
    /// schema, aligned sequences): better kept as text.
    const LISTING: usize = 1500;
    let mut labels: Vec<(usize, Option<(u32, u32)>)> = pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((i, p.as_ref()?.drawing.as_ref()?.label)))
        .collect();
    drawings::settle_labels(&mut labels, pages.len());
    for &(i, label) in &labels {
        if let Some(s) = pages[i].as_mut().and_then(|l| l.drawing.as_mut()) {
            s.label = label;
        }
    }
    for w in labels.windows(2) {
        let [(i, Some((a, m))), (j, Some((b, n)))] = *w else {
            continue;
        };
        if m != n || b <= a + 1 || (b - a) as usize != j - i {
            continue;
        }
        // The label counts all the document's pages, not its sheets (DE 10 2023 124 586 A1:
        // `43/82`): there a page of sentences without a figure label's line is no sheet.
        let counts_pages = m as usize == pages.len() && a as usize == i + 1;
        for (k, page) in (i + 1..).zip(&mut pages[i + 1..j]) {
            let Some(l) = page else { continue };
            let lines = every_line(l);
            let read: usize = lines
                .iter()
                .flat_map(|l| &l.words)
                .map(|w| w.text.chars().count())
                .sum();
            let tokens: Vec<&str> = lines
                .iter()
                .flat_map(|l| l.words.iter().map(|w| w.text.as_str()))
                .collect();
            if read < LISTING
                && l.body.iter().all(|b| !b.listing)
                && !(counts_pages && !l.evidence.figure_line && drawings::sentences(&tokens))
            {
                let mut s = drawings::sheet_anyway(&lines);
                s.label = Some((a + (k - i) as u32, m));
                l.drawing = Some(s);
            }
        }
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
        .flat_map(|s| s.figures.iter().cloned())
        .collect();
    let mut fixed = drawings::repair_figure_letters(&labels).into_iter();
    let sheets = pages
        .iter_mut()
        .flatten()
        .filter_map(|l| l.drawing.as_mut());
    for s in sheets {
        for (f, to) in s.figures.iter_mut().zip(&mut fixed) {
            for p in s.parts.iter_mut().filter(|p| p.figure == *f) {
                p.figure = to.clone();
            }
            *f = to;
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
            ((i > 0 && sheet(&pages[i - 1])) || pages.get(i + 1).is_some_and(sheet))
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
                            || pages.get(i + 1).is_some_and(sheet)))
            })
            .collect();
        if joins.is_empty() {
            break;
        }
        for i in joins {
            let Some(l) = pages[i].as_mut() else { continue };
            let lines = every_line(l);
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
    // A publication without drawings: no sheet with a figure label, and no page of its text
    // speaks of any. Its "sheets" are pages of chemical structures between lines of text, or a
    // search report (WO 2009/018551 A2: 22 of 55 pages, EP 0 000 017 A1).
    let mut words = 0;
    let named = pages.iter().flatten().any(|l| match &l.drawing {
        Some(s) => !s.figures.is_empty(),
        None => every_line(l).iter().any(|line| {
            words += line.words.len();
            drawings::names_drawings(&line.text())
        }),
    });
    let no_drawings = !named && words >= NO_DRAWINGS_WORDS;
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
                    .is_some_and(|s| no_drawings || s.label.is_none() && s.figures.is_empty())
            }) && (no_drawings || !(i > 0 && sheet(i - 1)) && !sheet(i + 1))
        })
        .collect();
    for i in lone {
        if let Some(l) = pages[i].as_mut() {
            l.drawing = None;
            // Split at its numbers as `analyze` splits a short page that is no sheet (JP
            // 2010-192104 A p. 102: formula lines and `【0484】` … `【0489】`, read as one
            // paragraph once the small recogniser made it a sheet).
            if l.body.iter().all(|b| !b.listing) {
                let blocks = std::mem::take(&mut l.body)
                    .into_iter()
                    .map(|b| b.lines)
                    .collect();
                let (blocks, splits) = paragraphs::split_at_numbers(blocks);
                l.evidence.number_splits = splits;
                l.body = blocks
                    .into_iter()
                    .map(|lines| Block {
                        listing: false,
                        lines,
                        continues: false,
                        column_label: None,
                    })
                    .collect();
            }
        }
    }
    settle_sheets(pages);
    let texts: Vec<String> = pages
        .iter()
        .flatten()
        // Nor a listing's page: a row's residues before its number are no term
        // (`gtgcagcttt aattgtgagc 20`).
        .filter(|l| l.drawing.is_none())
        .flat_map(|l| l.text_blocks())
        .map(|b| b.lines.iter().map(Line::text).collect::<Vec<_>>().join(" "))
        .collect();
    let signs = drawings::reference_signs(&texts);
    let beside_cjk = drawings::signs_beside_cjk(&texts);
    let named = |n: &String| signs.contains_key(n) || beside_cjk.contains(n);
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
    // On how many sheets each word and numeral occurs (running headers recur): upright
    // sheets only, as a turned sheet's header becomes a sideways strip OCR misses.
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut upright = 0;
    for l in pages.iter().flatten() {
        if let Some(s) = &l.drawing {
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
    let mut labels: Vec<Option<(u32, u32)>> = pages
        .iter()
        .flatten()
        .filter_map(|l| l.drawing.as_ref())
        .map(|s| s.label)
        .collect();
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
        // A device's own sign is on most sheets (`100`): kept if the description names it.
        // `29A` is one only then.
        let header = |n: &String| (recurring(n) || drawings::is_capital_sign(n)) && !named(n);
        s.numerals.retain(|n| !header(n));
        s.words.retain(|w| !recurring(w));
        // The figures' lists get the same cleaning (running headers, the page number,
        // words the description doesn't use).
        let page = match &l.page_label {
            Some(pages::PageNumber::Printed(p)) => Some(p.clone()),
            _ => None,
        };
        for part in &mut s.parts {
            part.numerals
                .retain(|n| !header(n) && Some(n) != page.as_ref());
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
    // A born-digital page set with wide line spacing falls into a block per line, which would
    // dilute the share (EP 24943010 description, born-digital: 407 numbered of 1533 blocks, so
    // nothing was joined and paragraph 0021 broke after `includes:`): there only blocks that
    // start a sentence (the block before ends one) count.
    let ends_sentence = |b: &Block| {
        b.lines.last().is_some_and(|l| {
            l.text()
                .trim_end()
                .ends_with(['.', ':', ';', '!', '?', '。', '：', '；', '！', '？', '．'])
        })
    };
    let blocks: Vec<&Block> = text_blocks().collect();
    // Only for a born-digital document whose blocks are lines (median at most 1.5 lines: set
    // with wide spacing); scans (OCR's blocks, EDREX pages with many one-line blocks among
    // them) count all blocks, as before.
    let mut sizes: Vec<usize> = blocks.iter().map(|b| b.lines.len()).collect();
    sizes.sort_unstable();
    let born_digital = pages
        .iter()
        .flatten()
        // A sequence listing's page is often a scan in a born-digital publication (PLAN 38).
        .filter(|l| l.drawing.is_none() && l.evidence.text_page && !l.evidence.sequence_listing)
        .all(|l| l.evidence.born_digital);
    let lines_as_blocks = born_digital
        && (sizes.get(sizes.len() / 2).is_some_and(|&m| m <= 1)
            || (sizes.len() >= 2 && sizes[sizes.len() / 2 - 1] + sizes[sizes.len() / 2] <= 3));
    let all = if lines_as_blocks {
        blocks
            .iter()
            .enumerate()
            .filter(|(i, _)| *i == 0 || ends_sentence(blocks[i - 1]))
            .count()
    } else {
        blocks.len()
    };
    let numbered = text_blocks()
        .filter(|b| first_word(b).is_some_and(|w| paranum::is_paragraph_number(&w)))
        .count();
    if numbered < 10 || 10 * numbered < 3 * all {
        return 0;
    }
    let mut joined = 0;
    let mut seen_number = false;
    // In a list: its items and the text after it are paragraphs of their own (ADR-0217).
    let mut in_list = false;
    // The block before ended mid-sentence: a full line of prose (eight words or more) without
    // a sentence end. Not a heading (`Claims`, `Revendications`) nor a CJK line.
    let mut open = false;
    for l in pages.iter_mut().flatten().filter(|l| l.drawing.is_none()) {
        for b in &mut l.body {
            let Some(w) = first_word(b) else { continue };
            let was_open = open;
            open = b.lines.last().is_some_and(|line| {
                line.words.len() >= 8
                    && !line.text().chars().any(|c| {
                        ('\u{3040}'..='\u{9FFF}').contains(&c)
                            || ('\u{AC00}'..='\u{D7AF}').contains(&c)
                    })
                    && !line
                        .text()
                        .trim_end()
                        .ends_with(['.', ':', ';', '!', '?', '。', '：', '；', '！', '？', '．'])
            });
            if paranum::is_paragraph_number(&w) {
                (seen_number, in_list) = (true, false);
                continue;
            }
            // A block of its own that starts with a dash is an item too (`paragraphs::list_starts`).
            let item = signs::opens_item(&b.lines[0])
                || !b.continues && signs::dash_item(&b.lines[0].text()).is_some();
            if item || in_list && !was_open {
                in_list = b.continues || item;
                continue;
            }
            // Mid-sentence, a block continues whatever its first word looks like: a line
            // starting `(Image Signal Processor, ISP), …` or `100. The mobile …` (EP 24943010,
            // born-digital) is no item nor claim.
            // Not a paragraph label OCR damaged (`[002'9] The screen`, `[0075`): its own paragraph.
            let label_like =
                w.starts_with(['[', '【']) && w.chars().filter(char::is_ascii_digit).count() >= 3;
            // Nor a heading (`DOCUMENTS CONSIDÉRÉS …`) or a search report's citation (`T
            // Anonymous: …`, `X US …`): an all-capitals first word or a lone capital.
            let letters: Vec<char> = w.chars().filter(|c| c.is_alphabetic()).collect();
            let capitals = !letters.is_empty()
                && letters.iter().all(|c| c.is_uppercase())
                && w.chars().all(|c| c.is_alphabetic() || "-'’:".contains(c));
            if seen_number && was_open && !label_like && !capitals && !b.continues {
                b.continues = true;
                joined += 1;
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
    // A page's first block continues nothing on its own page: a flag it carries is for a
    // block removed since (a running header over a claim, `EP… (marked-up)`, ran claim 12
    // into claim 11), so only the page before decides (ADR-0174).
    for l in pages.iter_mut().flatten() {
        if let Some(b) = l.body.first_mut() {
            b.continues = false;
        }
    }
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
    // A listing's pages take no part (their rules are a table's, below).
    let n = pages
        .iter()
        .flatten()
        .filter(|l| !l.evidence.sequence_listing)
        .count();
    for top in [true, false] {
        // Per page: its rules within the quarter.
        let near: Vec<Vec<f32>> = pages
            .iter()
            .map(|p| {
                p.as_ref().map_or(Vec::new(), |l| {
                    // A listing's rules are its table's (ST.26 printouts), not a header's.
                    if l.evidence.sequence_listing {
                        return Vec::new();
                    }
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
/// Words that end a line mid-phrase (`according to` / `Embodiment 3 …`).
const RUNNING_ON_WORDS: &[&str] = &[
    "to", "of", "the", "a", "an", "and", "or", "in", "on", "for", "with", "by", "from", "at", "as",
    "is", "are", "that", "which",
];

/// True if `line` carries on the sentence of `prev`: `prev` ends without a sentence end and
/// `line` starts with a lowercase letter, or `prev` ends with a word that needs more
/// (`according to` / `Embodiment 3 of this application;`).
fn continues_line(prev: &Line, line: &Line) -> bool {
    let p = prev.text();
    let p = p.trim_end();
    let open = !p.ends_with(['.', ':', ';', '!', '?', '。', '：', '；', '！', '？', '．']);
    let first = line.words.first().and_then(|w| w.text.chars().next());
    let last = p.rsplit(' ').next().unwrap_or("").to_lowercase();
    // A real word first (`o P : intermediate document` is a search report's legend).
    let word_first = line
        .words
        .first()
        .is_some_and(|w| w.text.chars().filter(|c| c.is_alphabetic()).count() >= 2);
    open && line.words.len() >= 3
        && word_first
        && !furniture_like(line)
        && (first.is_some_and(char::is_lowercase)
            || (RUNNING_ON_WORDS.contains(&last.as_str())
                && first.is_some_and(char::is_uppercase)
                // Not a running head ending in its page number (`Designed to Thrill: …
                // Feedback 387` after `… like empathy and`).
                && !line.words.last().is_some_and(|w| {
                    w.text.len() <= 4 && w.text.chars().all(|c| c.is_ascii_digit())
                })
                && line
                    .words
                    .iter()
                    .filter(|w| w.text.chars().next().is_some_and(char::is_lowercase))
                    .count()
                    >= 2))
}

/// True if `line` looks like page furniture rather than prose: a token mixing digits and
/// capitals (`P65031-WOEP`, `PCT/US2013/035486`), an all-capitals word (`EP`, `CHAPTER`,
/// `IOMMU`), two numbers or more (`Sep. 19, 2024`, `16 of 18`), or five digits in a row.
fn furniture_like(line: &Line) -> bool {
    let mut numbers = 0;
    for w in &line.words {
        let t = w.text.as_str();
        let digits = t.chars().filter(char::is_ascii_digit).count();
        let upper = t.chars().filter(|c| c.is_uppercase()).count();
        let letters = t.chars().filter(|c| c.is_alphabetic()).count();
        let run = t
            .split(|c: char| !c.is_ascii_digit())
            .map(str::len)
            .max()
            .unwrap_or(0);
        if (digits > 0 && upper > 0) || (letters >= 2 && upper == letters) || run >= 5 {
            return true;
        }
        numbers += usize::from(digits > 0);
    }
    // A page reference (`page 2 of`, `Seite 3`).
    let page_word = line.words.iter().any(|w| {
        matches!(
            w.text.to_lowercase().trim_end_matches(['.', ':']),
            "page" | "seite" | "pagina" | "página"
        )
    });
    numbers >= 2 || (page_word && numbers >= 1)
}

/// True if line `i` of a block belongs to a numbered paragraph: the block starts with a
/// paragraph number and line `i` is its first line, or every line up to `i` runs on
/// mid-sentence from the one before.
/// Whether a line starts with a claim label (`[Claim 4]`, `[Revendication 3]`, `Claim 9`,
/// `Anspruch 2`): a claim's start, never a running header or footer (PLAN 27).
fn opens_claim(line: &Line) -> bool {
    let w: Vec<&str> = line.words.iter().take(2).map(|w| w.text.as_str()).collect();
    let [a, b] = w[..] else {
        return false;
    };
    let b_digits = b.trim_end_matches([']', ')', '.', ':']);
    paranum::is_claim_label(&format!("{a} {b}"))
        || (["claim", "revendication", "anspruch"].contains(&a.to_lowercase().as_str())
            && (1..=3).contains(&b_digits.len())
            && b_digits.chars().all(|c| c.is_ascii_digit()))
}

fn numbered_line(lines: &[Line], i: usize) -> bool {
    let numbered = lines
        .first()
        .and_then(|l| l.words.first())
        .is_some_and(|w| paranum::is_paragraph_number(&w.text));
    let open = |l: &Line| {
        !l.text()
            .trim_end()
            .ends_with(['.', ':', ';', '!', '?', '。', '：', '；', '！', '？', '．'])
    };
    numbered
        && (i == 0 || (lines[..i].iter().all(open) && continues_line(&lines[i - 1], &lines[i])))
}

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
/// A running-line candidate: block, line, at the top, protected (`running_lines`), key.
type Candidate = (usize, usize, bool, bool, String);

/// Whether a line opens with a bracketed code, however garbled (`[11]`, `(1]`, `(19)`): a
/// front-page field, on a page known to be one.
fn opens_field(l: &Line) -> bool {
    l.words.first().is_some_and(|w| {
        let t = w.text.as_str();
        t.chars().count() <= 4
            && t.starts_with(['(', '['])
            && t.ends_with([')', ']'])
            && t.chars().any(|c| c.is_ascii_digit())
    })
}

fn running_lines(pages: &mut [Option<&mut PageLayout>]) {
    let n = pages.iter().flatten().count();
    // Per page: (block, line, top?) of the candidates, and their keys.
    // Each page's last body line, for a page whose first line continues it.
    let last_lines: Vec<Option<Line>> = pages
        .iter()
        .map(|p| {
            p.as_ref()
                .and_then(|l| l.body.iter().rev().find_map(|b| b.lines.last()).cloned())
        })
        .collect();
    let candidates: Vec<Vec<Candidate>> = pages
        .iter()
        .enumerate()
        .map(|(page, p)| {
            let Some(l) = p else { return Vec::new() };
            let before = page.checked_sub(1).and_then(|k| last_lines[k].as_ref());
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
                // Nor a sequence listing's own line: ST.26 headings recur at page tops
                // (`3-38 Sequences`, `3-38-1 Sequence Number [ID] 38`), as do residue rows.
                .filter(|&(b, i, _)| {
                    !(l.evidence.sequence_listing
                        && crate::pipeline::content::sequences::listing_line(&l.body[b].lines[i]))
                })
                // Nor a line of a paragraph running on: a page beginning `With reference to
                // the first aspect, in some implementations of the first aspect, the` three
                // times lost that line from the paragraph (owner's review, EP description).
                .filter(|&(b, i, t)| !runs_on(&l.body[b].lines, i, t))
                // Nor a numbered paragraph's line: its first (`[00206] The following describes
                // … step S104.`, a one-line paragraph at a page bottom, recurring with other
                // step numbers on three pages), or one continuing a line of it mid-sentence
                // (`… according` / `to Embodiment 1 of this application.` at a page top).
                // EP 24943010 description, born-digital: four paragraphs lost, three cut.
                // Lines of a numbered paragraph, or carrying on the sentence of the line before
                // in reading order, are protected: still counted as candidates (so a header
                // recurring on other pages is still found), but not removed here. Born-digital
                // pages set with wide spacing make each line a block of its own, so the block
                // rules above don't see them (`… according` / `to Embodiment 1 of this
                // application.`; `[00206] The following describes … step S104.`; EP 24943010).
                .map(|(b, i, t)| {
                    // The page's first line continues the previous page's last.
                    let prev = if i > 0 {
                        l.body[b].lines.get(i - 1)
                    } else {
                        (0..b).rev().find_map(|k| l.body[k].lines.last()).or(before)
                    };
                    // A field of the first page (`[11] 4,041,467`, read `(1] 4,041,467`: the
                    // patent number every page's header repeats) is protected too (owner's
                    // INID check).
                    let field = page == 0 && opens_field(&l.body[b].lines[i]);
                    // A claim's label (`[Claim 4]` the last line of a page, `[Claim 9]` the
                    // first: owner's Windows run lost both claims, PLAN 27) is no running line.
                    let protected = numbered_line(&l.body[b].lines, i)
                        || opens_claim(&l.body[b].lines[i])
                        || field
                        || prev.is_some_and(|p| continues_line(p, &l.body[b].lines[i]));
                    (b, i, t, protected)
                })
                .map(|(b, i, t, p)| (b, i, t, p, running::key(&l.body[b].lines[i].text())))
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
    // Each page's header and footer lines already removed (per page): they recur too (CN:
    // `CN 118885068 A` removed as the header of the description's pages, left in the body of
    // the short last claims page).
    let furniture: Vec<Vec<String>> = pages
        .iter()
        .map(|p| {
            p.as_ref().map_or_else(Vec::new, |l| {
                l.header
                    .iter()
                    .chain(&l.footer)
                    .map(|x| running::key(&x.text()))
                    .collect()
            })
        })
        .collect();
    // Pages with a similar candidate, or the same line as header or footer, per key.
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (.., k) in candidates.iter().flatten() {
        seen.entry(k.as_str()).or_insert_with(|| {
            candidates
                .iter()
                .zip(&furniture)
                .filter(|(cs, f)| {
                    cs.iter().any(|(.., o)| running::similar(k, o))
                        // The same line, not just a similar one: a thesis's contents entry
                        // `4 Feedback Modalities 57` is like its running head `Chapter 4 –
                        // Feedback Modalities`, removed on the chapter's pages.
                        // With a number (`CN 118885068 A`): a word alone (`phone`, the end
                        // of `Tele-` at a column top) or a heading (`TABLE OF CONTENTS`) is no
                        // proof.
                        || (k.contains('#') && f.iter().any(|o| o == k))
                })
                .count()
        });
    }
    let need = running::needed(n);
    // Sentences among them, with how often each recurs word for word.
    let mut sentences: HashMap<String, usize> = HashMap::new();
    for (page, cs) in pages.iter().zip(&candidates) {
        let Some(l) = page else { continue };
        for (b, i, ..) in cs {
            let t = l.body[*b].lines[*i].text();
            if running::sentence(&t) {
                *sentences.entry(t).or_default() += 1;
            }
        }
    }
    for (page, cs) in pages.iter_mut().zip(&candidates) {
        let Some(l) = page else { continue };
        let mut moved: Vec<(usize, usize, bool)> = cs
            .iter()
            .filter(|(b, i, _, protected, k)| {
                !*protected
                    && seen[k.as_str()] >= need
                    && sentences
                        .get(&l.body[*b].lines[*i].text())
                        .is_none_or(|&n| n >= need)
            })
            .map(|&(b, i, t, ..)| (b, i, t))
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
        // A column's number passes from a block that goes to the next one.
        for i in 1..l.body.len() {
            if l.body[i - 1].lines.is_empty() && l.body[i].column_label.is_none() {
                l.body[i].column_label = l.body[i - 1].column_label.take();
            }
        }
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
    let mut keep = margins::repeated(&candidates);
    // A line next to the body that carries on a sentence is the paragraph's, not a running
    // line, however often lines like it recur (`Embodiment 3 of this application.` under the
    // header after `… according to` at the previous page's end; EP 24943010, born-digital).
    let y_top = |l: &Line| l.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
    let last_body: Vec<Option<Line>> = pages
        .iter()
        .flatten()
        .map(|l| l.body.iter().rev().find_map(|b| b.lines.last()).cloned())
        .collect();
    for (k, l) in pages.iter().flatten().enumerate() {
        let n_header = l.header.len();
        // The header line lowest on the page, after the previous page's last body line.
        if let Some((i, line)) = l
            .header
            .iter()
            .enumerate()
            .max_by(|a, b| y_top(a.1).total_cmp(&y_top(b.1)))
            && let Some(prev) = k.checked_sub(1).and_then(|j| last_body[j].as_ref())
            && continues_line(prev, line)
        {
            keep[k][i] = false;
        }
        // The footer line highest on the page, after the page's own last body line.
        if let Some((i, line)) = l
            .footer
            .iter()
            .enumerate()
            .min_by(|a, b| y_top(a.1).total_cmp(&y_top(b.1)))
            && let Some(prev) = last_body[k].as_ref()
            && continues_line(prev, line)
        {
            keep[k][n_header + i] = false;
        }
        // An inserted page's number (`1a`, read `la`) is printed on that page only, and reads
        // like a word carrying on a sentence: it stays a page number.
        for (i, line) in l.header.iter().chain(&l.footer).enumerate() {
            if margins::inserted(&line.text()).is_some() {
                keep[k][i] = true;
            }
        }
    }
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
                        listing: false,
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

pub(crate) fn median(mut v: Vec<f32>) -> Option<f32> {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied()
}

/// Born-digital pages keep the PDF's drawing order, which is reading order but for a block
/// the PDF draws late: when the blocks drawn before it (running lines in the top and bottom
/// bands aside) are, in their order, first all wholly above it and then all wholly below it,
/// one of them at least, and one of those in the same column, it goes between them (EP 3 242
/// 684 B1 p. 42: the end of a table at the top drawn after `SEQUENCE LISTING` below it, so the
/// table no longer joined its beginning on the page before; EP 0 893 409 B1 p. 34: a small
/// table under [0274] drawn after [0278]). On a page of two columns the blocks before never
/// part so, the left column's lower blocks coming before the right column's upper ones.
pub fn drawn_out_of_order(body: &mut Vec<Block>, height: f32) {
    let band = 0.08 * height;
    let span = |b: &Block| {
        let ws = b.lines.iter().flat_map(|l| &l.words);
        (
            ws.clone().map(|w| w.x0).fold(f32::MAX, f32::min),
            ws.clone().map(|w| w.x1).fold(f32::MIN, f32::max),
            ws.clone().map(|w| w.y0).fold(f32::MAX, f32::min),
            ws.map(|w| w.y1).fold(f32::MIN, f32::max),
        )
    };
    let running = |b: &Block| {
        let (_, _, y0, y1) = span(b);
        b.lines.len() == 1 && (y1 < band || y0 > height - band)
    };
    // Blocks in their new order, each with whether it was moved: a moved block does not part
    // the blocks before a later one (a front page whose note at the foot is drawn first, then
    // the office's names and every field above it: all go ahead of the note, in their order).
    let mut out: Vec<(Block, bool)> = Vec::new();
    for b in std::mem::take(body) {
        let (x0, x1, y0, y1) = span(&b);
        // A line in the top band goes too (`Europäisches Patentamt` over `European Patent
        // Office`, both drawn after the front page's note at its foot); one at the foot never.
        if running(&b) && y0 >= band {
            out.push((b, false));
            continue;
        }
        let before: Vec<(usize, (f32, f32, f32, f32))> = out
            .iter()
            .enumerate()
            .filter(|(_, (r, moved))| !moved && !running(r))
            .map(|(i, (r, _))| (i, span(r)))
            .collect();
        let above = before.iter().take_while(|(_, r)| r.3 < y0).count();
        let below = &before[above..];
        let moves = !below.is_empty()
            && below.iter().all(|(_, r)| r.2 > y1)
            && before.iter().any(|(_, r)| x0 < r.1 && x1 > r.0);
        if moves {
            // After the last block above, or ahead of the first block that is not a running
            // line when none is above.
            let at = below[0].0;
            out.insert(at, (b, true));
        } else {
            out.push((b, false));
        }
    }
    *body = out.into_iter().map(|(b, _)| b).collect();
}

/// The lines at a page's very top and bottom, where an edrex header is (also when layout leaves
/// it a body line: no gap below it on an overlay page).
fn page_edges<'a>(lines: impl Iterator<Item = &'a Line>, h: f32) -> impl Iterator<Item = &'a Line> {
    lines.filter(move |l| {
        !l.words.is_empty() && (line_top(l) < 0.06 * h || line_bottom(l) > 0.94 * h)
    })
}

/// Whether an edrex header gives the page a text page's number (not a drawing sheet's `1/10`).
fn edrex_text_page<'a>(lines: impl Iterator<Item = &'a Line>, h: f32) -> bool {
    margins::edrex_label(page_edges(lines, h)).is_some()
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
    let lines: Vec<String> = all_lines().map(Line::text).collect();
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
            >= TEXT_LINES
            // A printed paragraph number starting a line of text: a description page, however
            // little text it has above a table (EP 4 024 803 A1 p. 10: `[0064]`, `[0065]`
            // above Tableau 2, read as a drawing sheet). Or a dependent claim, its reference
            // within three lines: the claims' last page, before the first drawing sheet.
            || lines.iter().enumerate().any(|(i, text)| {
                text.chars().count() >= TEXT_LINE_CHARS
                    && (crate::pipeline::patent::numbering::label(text).is_some()
                        || text.starts_with(|c: char| c.is_ascii_digit())
                            && crate::pipeline::patent::claims::opens_dependent(
                                &lines[i..lines.len().min(i + 3)].join(" "),
                            ))
            })
            // An EPO file's typed header naming a text page (`DESCRIPTION … 1(a) → 2`), however
            // little text the page holds (an inserted page of two lines).
            || edrex_text_page(all_lines(), h),
        ..Default::default()
    };
    let passthrough = |ev: Evidence| PageLayout {
        width: page.width,
        height: page.height,
        body: page
            .paragraphs
            .iter()
            .map(|p| Block {
                listing: false,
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
        structures: Vec::new(),
        formulas: Vec::new(),
        pictures: Vec::new(),
    };
    let lines: Vec<Line> = all_lines().cloned().collect();
    // A listing's last page where the claims begin: the listing's rows above them, the rest
    // laid out as any page (EP 95929591 B1 p. 119, US 12522651 B2 p. 38).
    if let Some(cut) = crate::pipeline::content::sequences::claims_cut(&lines) {
        let above = |l: &Line| {
            let n = l.words.len().max(1) as f32;
            l.words.iter().map(|w| (w.y0 + w.y1) / 2.0).sum::<f32>() / n < cut
        };
        let listing: Vec<Line> = lines.iter().filter(|l| above(l)).cloned().collect();
        let mut rest = page.clone();
        for p in &mut rest.paragraphs {
            p.lines.retain(|l| !above(l));
        }
        rest.paragraphs.retain(|p| !p.lines.is_empty());
        let mut layout = analyze(&rest);
        let rows: Vec<Block> = crate::pipeline::content::sequences::rows(&listing)
            .into_iter()
            .map(|l| Block {
                listing: true,
                lines: vec![l],
                continues: false,
                column_label: None,
            })
            .collect();
        layout.evidence.sequence_listing = true;
        layout.body.splice(0..0, rows);
        return layout;
    }
    // A sequence listing's page: its rows, not the columns OCR makes of its groups of ten.
    if crate::pipeline::content::sequences::listing_page(&lines) {
        ev.sequence_listing = true;
        // A block a row, as a page of short lines is elsewhere: document-wide counts of
        // blocks (`join_unnumbered`) see the page as before.
        let rows = crate::pipeline::content::sequences::rows(&lines);
        return PageLayout {
            body: rows
                .into_iter()
                .map(|l| Block {
                    listing: true,
                    lines: vec![l],
                    continues: false,
                    column_label: None,
                })
                .collect(),
            ..passthrough(ev)
        };
    }
    ev.figure_line = drawings::has_figure_line(&lines);
    if !ev.text_page {
        // A list of reference signs in two columns: text, a row a line (no drawing sheet).
        if let Some(rows) = drawings::sign_list(&lines) {
            return PageLayout {
                body: rows
                    .into_iter()
                    .map(|l| Block {
                        listing: false,
                        lines: vec![l],
                        continues: false,
                        column_label: None,
                    })
                    .collect(),
                ..passthrough(ev)
            };
        }
        let drawing = drawings::sheet(&lines);
        let mut out = passthrough(ev);
        // A short page that is no drawing sheet (the last page of the claims, a few lines)
        // is still split at claim and paragraph numbers (TW: `風格。` `【請求項39】…` in
        // one OCR paragraph).
        if drawing.is_none() {
            // EP's margin line numbers (5 … 55) on a page whose table or sequence listing is
            // an image: removed (only they: the table's own small numbers stay).
            let margin = drawings::margin_numbers(&lines);
            let mut blocks: Vec<Vec<Line>> = Vec::new();
            for b in &out.body {
                let (gone, kept): (Vec<Line>, Vec<Line>) =
                    b.lines.iter().cloned().partition(|l| {
                        matches!(&l.words[..], [w] if margin.contains(&(w.x0.to_bits(), w.y0.to_bits())))
                    });
                out.removed.extend(gone);
                if !kept.is_empty() {
                    blocks.push(kept);
                }
            }
            let (blocks, splits) = paragraphs::split_at_numbers(blocks);
            out.evidence.number_splits = splits;
            out.body = blocks
                .into_iter()
                .map(|lines| Block {
                    listing: false,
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
    // A front page's fields are no page furniture: on a page where three lines or more open
    // with a printed INID code, those lines stay in the body, garbled codes too (owner's INID
    // check: US 4,041,467's `[11] 4,041,467`, read `(1]`, repeats the running header; DE
    // 103 13 645's `(19)` was taken for the page number). A JP page's `(12) JP 2024-…`
    // header is alone.
    let opens_code = |l: &Line| {
        l.words
            .first()
            .is_some_and(|w| crate::pipeline::patent::inid::printed(&w.text).is_some())
    };
    if lines.iter().filter(|l| opens_code(l)).count() >= 3 {
        hi.retain(|&i| !opens_field(&lines[i]));
        fi.retain(|&i| !opens_field(&lines[i]));
    }
    let header: Vec<&Line> = hi.iter().map(|&i| &lines[i]).collect();
    let footer: Vec<&Line> = fi.iter().map(|&i| &lines[i]).collect();
    let edge = page_edges(lines.iter(), h);
    // No inserted page (`12a`) is a front page: it is a sign of the drawing there (US
    // 6,001,209's `290b`; EP 1 306 797 A2's `2b`, where OCR read the circled codes as marks).
    let field = |l: &&Line| !crate::pipeline::patent::inid::fields(&l.text()).is_empty();
    let front = lines.iter().filter(field).count() >= 3;
    let mut page_label = margins::edrex_label(
        header
            .iter()
            .copied()
            .chain(footer.iter().copied())
            .chain(edge),
    )
    .or_else(|| margins::page_label(&footer, &header, w, line_height))
    .filter(|n| !front || !n.ends_with(|c: char| c.is_ascii_lowercase()))
    .map(pages::PageNumber::Printed);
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
    let mut furniture_text: Vec<String> = Vec::new();
    if margins::furniture_head(&blocks, w) {
        let line = blocks[0].remove(0);
        ev.header.push(line.text());
        furniture_text.push(line.text());
        header_lines.push(line);
        blocks.retain(|b| !b.is_empty());
    }
    // Page numbers right after the text of a short page, or with their digit missed.
    let furniture = margins::furniture_tail(&blocks);
    for b in blocks.split_off(blocks.len() - furniture) {
        furniture_text.extend(b.iter().map(|l| l.text()));
        footer_lines.extend(b);
        ev.footer
            .push(footer_lines.last().map(|l| l.text()).unwrap_or_default());
    }
    // An inserted page's number (`1a`) among them, where the margins had none: its number.
    if page_label.is_none() && !front {
        page_label = furniture_text
            .iter()
            .find_map(|t| margins::inserted(t))
            .map(pages::PageNumber::Printed);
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
            listing: false,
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
        structures: Vec::new(),
        formulas: Vec::new(),
        pictures: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Style, Word};

    #[test]
    fn a_page_opens_with_its_own_paragraph_after_its_header_went() {
        let line = |t: &str, y: f32| Line {
            words: t
                .split(' ')
                .enumerate()
                .map(|(i, w)| Word {
                    text: w.into(),
                    x0: 300.0 + 120.0 * i as f32,
                    y0: y,
                    x1: 400.0 + 120.0 * i as f32,
                    y1: y + 40.0,
                    style: Style::default(),
                })
                .collect(),
        };
        let page = |body: Vec<Block>| PageLayout {
            width: 2480,
            height: 3508,
            body,
            removed: Vec::new(),
            header: Vec::new(),
            footer: Vec::new(),
            page_label: None,
            evidence: Evidence {
                text_page: true,
                ..Default::default()
            },
            drawing: None,
            flowcharts: Vec::new(),
            tables: Vec::new(),
            structures: Vec::new(),
            formulas: Vec::new(),
            pictures: Vec::new(),
        };
        // Claim 11 ends page 3; page 4's claim 12 had continued the running header above
        // it, removed since (`1312.`: 13 struck, 12 inserted, read as one number).
        let mut p3 = page(vec![Block {
            listing: false,
            lines: vec![
                line(
                    "11. The display module according to claim 1, wherein the",
                    3000.0,
                ),
                line("radius is greater than or equal to 0.5 mm.", 3060.0),
            ],
            continues: false,
            column_label: None,
        }]);
        let mut p4 = page(vec![Block {
            listing: false,
            lines: vec![line(
                "1312. The display module according to claim 1,",
                300.0,
            )],
            continues: true,
            column_label: None,
        }]);
        assert_eq!(join_pages(&mut [Some(&mut p3), Some(&mut p4)]), 0);
        assert!(!p4.body[0].continues);
    }

    /// A page of one line, or a drawing sheet with that label.
    fn page_or_sheet(t: &str, label: Option<Option<(u32, u32)>>) -> PageLayout {
        let words = t.split(' ').map(|w| Word {
            text: w.into(),
            x0: 0.0,
            y0: 0.0,
            x1: 50.0,
            y1: 20.0,
            style: Style::default(),
        });
        let mut l = analyze(&PageText {
            confidence: None,
            width: 2480,
            height: 3508,
            paragraphs: vec![Paragraph {
                lines: vec![Line {
                    words: words.collect(),
                }],
            }],
        });
        l.drawing = label.map(|label| drawings::Sheet {
            label,
            ..Default::default()
        });
        l
    }

    #[test]
    fn a_publication_that_names_no_drawing_has_none() {
        let sheets = |text: &str, times: usize| {
            let long = vec![text; times].join(" ");
            let mut pages = [
                page_or_sheet(&long, None),
                page_or_sheet("Where When and When", Some(Some((1, 2)))),
                page_or_sheet("Where When and When", Some(Some((2, 2)))),
            ];
            reconcile(&mut pages.iter_mut().map(Some).collect::<Vec<_>>());
            pages.iter().filter(|p| p.drawing.is_some()).count()
        };
        assert_eq!(sheets("a compound of the general formula", 200), 0);
        assert_eq!(sheets("the compound of Fig. 1 and its use", 200), 2);
        // Too little text to tell.
        assert_eq!(sheets("a compound of the general formula", 20), 2);
    }

    #[test]
    fn a_page_between_two_sheets_is_one_unless_it_is_text() {
        let page = |t: &str, label: Option<(u32, u32)>| page_or_sheet(t, label.map(Some));
        let claim = "20. Medium nach Anspruch 17 wobei das Erzeugen der Daten mit dem Netz erfolgt";
        let settled = |a, b, before: usize| {
            let mut pages: Vec<PageLayout> = (0..before).map(|_| page("text", None)).collect();
            pages.extend([page("", Some(a)), page(claim, None), page("", Some(b))]);
            settle_sheets(&mut pages.iter_mut().map(Some).collect::<Vec<_>>());
            pages[before + 1].drawing.as_ref().and_then(|s| s.label)
        };
        // Sheets counted by themselves; then every page of the document counted, `2/4`.
        assert_eq!(settled((1, 3), (3, 3), 4), Some((2, 3)));
        assert_eq!(settled((2, 4), (4, 4), 1), None);
    }

    #[test]
    fn a_lone_sheet_given_back_as_text_is_split_at_its_numbers() {
        let line = |t: &str, y: f32| Line {
            words: vec![Word {
                text: t.into(),
                x0: 230.0,
                y0: y,
                x1: 230.0 + 50.0 * t.chars().count() as f32,
                y1: y + 54.0,
                style: Style::default(),
            }],
        };
        // JP 2010-192104 A p. 102: a page of formula lines with few long ones, taken for a
        // sheet, has neither label nor figure and no sheet beside it.
        let mut p = PageLayout {
            width: 2480,
            height: 3508,
            body: vec![Block {
                listing: false,
                lines: vec![
                    line("A10=5.4053137×10-5", 340.0),
                    line("【0484】", 390.0),
                    line("回折面係数", 456.0),
                    line("【0485】", 809.0),
                    line("実施例7", 867.0),
                ],
                continues: false,
                column_label: None,
            }],
            removed: Vec::new(),
            header: Vec::new(),
            footer: Vec::new(),
            page_label: None,
            evidence: Evidence::default(),
            drawing: Some(drawings::Sheet::default()),
            flowcharts: Vec::new(),
            tables: Vec::new(),
            structures: Vec::new(),
            formulas: Vec::new(),
            pictures: Vec::new(),
        };
        reconcile(&mut [Some(&mut p)]);
        assert!(p.drawing.is_none());
        let starts: Vec<String> = p.body.iter().map(|b| b.lines[0].text()).collect();
        assert_eq!(starts, ["A10=5.4053137×10-5", "【0484】", "【0485】"]);
    }

    #[test]
    fn a_page_with_a_dependent_claim_is_text() {
        // The claims' last page, its reference on the second line.
        let page = |texts: &[&str]| PageText {
            width: 2480,
            height: 3508,
            paragraphs: vec![crate::pipeline::ocr::Paragraph {
                lines: (0..)
                    .zip(texts)
                    .map(|(k, t)| Line {
                        words: (0..)
                            .zip(t.split(' '))
                            .map(|(i, w)| Word {
                                text: w.into(),
                                x0: 300.0 + 150.0 * i as f32,
                                y0: 300.0 + 60.0 * k as f32,
                                x1: 430.0 + 150.0 * i as f32,
                                y1: 340.0 + 60.0 * k as f32,
                                style: Style::default(),
                            })
                            .collect(),
                    })
                    .collect(),
            }],
            ..Default::default()
        };
        let claim = [
            "6. Verfahren zur Herstellung von Mitteln, dadurch gekennzeichnet, daß",
            "man Salze gemäß Anspruch 1 mit Streckmitteln vermischt.",
        ];
        assert!(analyze(&page(&claim)).evidence.text_page);
        assert!(!analyze(&page(&claim[..1])).evidence.text_page);
    }

    #[test]
    fn a_sign_of_the_front_page_drawing_is_no_page_number() {
        let line = |k: usize, x: f32, t: &str| Line {
            words: (0..)
                .zip(t.split(' '))
                .map(|(i, w)| Word {
                    text: w.into(),
                    x0: x + 150.0 * i as f32,
                    y0: 300.0 + 60.0 * k as f32,
                    x1: x + 130.0 + 150.0 * i as f32,
                    y1: 340.0 + 60.0 * k as f32,
                    style: Style::default(),
                })
                .collect(),
        };
        let label = |fields: [&str; 3]| {
            let mut lines: Vec<Line> = (0..).zip(fields).map(|(k, t)| line(k, 300.0, t)).collect();
            let text = "a sheet of paper which is divided by lines of holes";
            lines.extend((4..30).map(|k| line(k, 300.0, text)));
            lines.push(line(50, 1180.0, "290b"));
            let page = PageText {
                width: 2480,
                height: 3508,
                paragraphs: vec![crate::pipeline::ocr::Paragraph { lines }],
                ..Default::default()
            };
            analyze(&page).page_label
        };
        let front = ["[54] DIVISIBLE SHEET", "[21] Appl. No.", "[22] Filed: Mar."];
        assert_eq!(label(front), None);
        let garbled = ["@ Application number:", "® Date of filing:", "® Priority:"];
        assert_eq!(label(garbled), None);
        let inserted = ["The sheet is", "divided by a", "perforated line."];
        let printed = pages::PageNumber::Printed("290b".into());
        assert_eq!(label(inserted), Some(printed));
    }

    #[test]
    fn a_block_drawn_late_goes_up() {
        let block = |y: f32, x: f32| Block {
            listing: false,
            lines: vec![Line {
                words: vec![Word {
                    text: "w".into(),
                    x0: x,
                    y0: y,
                    x1: x + 400.0,
                    y1: y + 40.0,
                    style: Style::default(),
                }],
            }],
            continues: false,
            column_label: None,
        };
        // Running header, `SEQUENCE LISTING` below, then the table drawn last at the top.
        let mut body = vec![
            block(100.0, 300.0),
            block(2700.0, 300.0),
            block(2800.0, 300.0),
            block(400.0, 300.0),
        ];
        drawn_out_of_order(&mut body, 3500.0);
        let ys: Vec<f32> = body.iter().map(|b| b.lines[0].words[0].y0).collect();
        assert_eq!(ys, [100.0, 400.0, 2700.0, 2800.0]);
        // Two columns: the right column's top after the left column stays.
        let mut cols = vec![
            block(400.0, 100.0),
            block(2000.0, 100.0),
            block(400.0, 1300.0),
        ];
        drawn_out_of_order(&mut cols, 3500.0);
        let xs: Vec<f32> = cols.iter().map(|b| b.lines[0].words[0].x0).collect();
        assert_eq!(xs, [100.0, 100.0, 1300.0]);
        // A front page: the notice at its foot drawn first, then the office's names at the
        // top, the first in the top band: both go up, in their order.
        let mut front = vec![
            block(3000.0, 300.0),
            block(100.0, 300.0),
            block(300.0, 300.0),
            block(250.0, 500.0),
            block(600.0, 300.0),
        ];
        drawn_out_of_order(&mut front, 3500.0);
        let ys: Vec<f32> = front.iter().map(|b| b.lines[0].words[0].y0).collect();
        assert_eq!(ys, [100.0, 300.0, 250.0, 600.0, 3000.0]);
        // EP 0 893 409 B1 p. 34: a small table under [0274] drawn after [0278] goes between.
        let mut page = vec![
            block(300.0, 300.0),
            block(1260.0, 300.0),
            block(1530.0, 300.0),
            block(2460.0, 300.0),
            block(1370.0, 500.0),
        ];
        drawn_out_of_order(&mut page, 3500.0);
        let ys: Vec<f32> = page.iter().map(|b| b.lines[0].words[0].y0).collect();
        assert_eq!(ys, [300.0, 1260.0, 1370.0, 1530.0, 2460.0]);
    }

    #[test]
    fn claim_labels_open_claims_and_are_no_running_lines() {
        for t in [
            "[Claim 4]",
            "[Claim 11) The apparatus",
            "Claim 9. The apparatus",
            "[Revendication 3] Procédé",
            "Anspruch 2",
        ] {
            assert!(opens_claim(&line(t)), "{t}");
        }
        for t in ["Claims", "The claim 4 of", "[0004] The", "Claim"] {
            assert!(!opens_claim(&line(t)), "{t}");
        }
    }

    fn line(text: &str) -> Line {
        Line {
            words: text
                .split_whitespace()
                .enumerate()
                .map(|(i, t)| Word {
                    text: t.to_string(),
                    x0: i as f32 * 50.0,
                    y0: 0.0,
                    x1: i as f32 * 50.0 + 40.0,
                    y1: 10.0,
                    style: Style::default(),
                })
                .collect(),
        }
    }

    #[test]
    fn a_line_carrying_on_a_sentence_is_no_running_line() {
        let prev = line("FIG. 11A and FIG. 11B are a third flowchart according");
        assert!(continues_line(
            &prev,
            &line("to Embodiment 1 of this application.")
        ));
        let prev = line("a first flowchart of a message display method according to");
        assert!(continues_line(
            &prev,
            &line("Embodiment 3 of this application.")
        ));
        // A header after a finished sentence, or a number after an open one, is furniture.
        assert!(!continues_line(
            &line("the end of a paragraph."),
            &line("to Embodiment 1")
        ));
        assert!(!continues_line(
            &line("the scenario recognition"),
            &line("24943010.9")
        ));
        assert!(!continues_line(
            &line("the scenario recognition"),
            &line("P65031-WOEP English")
        ));
        // After a page ending `… to the`, a header is still a header.
        let ended_on_the = line("which the first engine sends to the");
        for header in [
            "WO 2014/011266 PCT/US2013/035486",
            "EP 1 058 924 B1",
            "Sensors 2021, 21, 3580 16 of 18",
            "amended",
        ] {
            assert!(!continues_line(&ended_on_the, &line(header)), "{header}");
        }
        let ended_on_and = line("Finally, by overcoming barriers like empathy and");
        let header = line("Designed to Thrill: Exploring the Effects of Multimodal Feedback 387");
        assert!(!continues_line(&ended_on_and, &header));
    }

    #[test]
    fn a_numbered_paragraphs_lines() {
        let lines = [
            line("[00207] FIG. 11A and FIG. 11B are a flowchart according"),
            line("to Embodiment 1 of this application."),
            line("P65031-WOEP English Translation"),
        ];
        assert!(numbered_line(&lines, 0));
        assert!(numbered_line(&lines, 1));
        assert!(!numbered_line(&lines, 2));
    }
}
