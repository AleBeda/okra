//! The document's paragraphs, written page by page: running text joined over column and page
//! breaks, and what stands between it (`inserts`) in paragraphs of its own.

use super::drawings::{ChartRepair, chart_paragraphs, describe, figure_of_chart};
use super::inserts::{Inserts, What};
use super::wording::Wording;
use super::{MARK, Marker, Options, PageContent, Paragraph, UNDER, description};
use super::{marked_line, marks, place, sanitize};
use crate::pipeline::content::{chem, code, footnotes, sections, tables};
use crate::pipeline::layout::{Block, PageLayout};
use crate::pipeline::ocr::Line;
use crate::pipeline::patent::numbering;
use crate::pipeline::repair::signs;

pub(super) struct Flow<'a> {
    opts: &'a Options,
    wording: Wording,
    /// Monospace marks code: not in a document set mostly in it (decided once).
    mono_code: bool,
    charts: ChartRepair,
    out: Vec<Paragraph>,
    /// The paragraph still open: its lines, and the markers in them.
    open: Vec<String>,
    open_markers: Vec<Marker>,
    /// Markers waiting for the text that follows.
    pending: Vec<Marker>,
    /// Footnotes and charts moved out of the flow, and where they go (index into `out`).
    notes: Vec<(usize, Paragraph)>,
    /// In the bibliography: no footnotes there.
    in_refs: bool,
    lists: Lists,
    /// The left edge of the column being written.
    left: f32,
    /// The last table written (index into `out`, columns), for tables running on.
    last_table: Option<(usize, usize)>,
    /// The code listing last written (its region on its page, index into `out`), for a
    /// listing running on in the next block or onto the next page (PLAN 24).
    open_code: Option<(usize, usize)>,
}

/// The lists open: where the bullets of their items stand, the outermost first, from the left
/// edge of their column.
#[derive(Default)]
struct Lists(Vec<f32>);

impl Lists {
    /// How many items the item whose first line is `line` is under; `None`: no item, and the
    /// lists end.
    fn depth(&mut self, line: &Line, left: f32) -> Option<usize> {
        let first = line.words.first()?;
        let (x, near) = (first.x0 - left, 0.5 * (first.y1 - first.y0));
        let sub = signs::sub_sign(&first.text)
            && line.words.len() > 1
            && self.0.first().is_some_and(|&b| x > b + near);
        if !sub && !signs::opens_item(line) {
            self.0.clear();
            return None;
        }
        self.0.retain(|&b| b <= x + near);
        if self.0.last().is_none_or(|&b| b < x - near) {
            self.0.push(x);
        }
        Some(self.0.len() - 1)
    }
}

/// The left edge of the block's column.
fn column_left(layout: &PageLayout, block: &Block) -> f32 {
    let x0 = |b: &Block| {
        let words = b.lines.iter().filter_map(|l| l.words.first());
        words.map(|w| w.x0).fold(f32::MAX, f32::min)
    };
    let middle = 0.45 * layout.width as f32;
    let right = layout.evidence.columnar && x0(block) >= middle;
    let edges = layout.body.iter().map(x0);
    edges
        .filter(|&x| !right || x >= middle)
        .fold(f32::MAX, f32::min)
}

/// What of a page's inserts is written already.
struct Written {
    tables: Vec<bool>,
    structures: Vec<bool>,
    /// Formula regions written as LaTeX: their other blocks are not written.
    latex: Vec<usize>,
    /// The formula region last written, and its paragraph (index into `out`).
    formula: Option<(usize, usize)>,
}

impl<'a> Flow<'a> {
    pub fn new(pages: &[PageContent], opts: &'a Options) -> Self {
        let lines = || {
            pages
                .iter()
                .filter_map(|p| match p {
                    PageContent::Layout(l) => Some(l),
                    PageContent::Extracted(_) => None,
                })
                .flat_map(|l| l.body.iter().flat_map(|b| &b.lines))
        };
        let description = if opts.mermaid {
            description(pages)
        } else {
            Vec::new()
        };
        Flow {
            opts,
            wording: Wording::of(&lines().map(Line::text).collect::<Vec<_>>()),
            mono_code: code::mono_marks_code(lines().flat_map(|l| &l.words)),
            charts: ChartRepair::new(&description),
            out: Vec::new(),
            open: Vec::new(),
            open_markers: Vec::new(),
            pending: Vec::new(),
            notes: Vec::new(),
            in_refs: false,
            lists: Lists::default(),
            left: 0.0,
            last_table: None,
            open_code: None,
        }
    }

    /// Page `i` (0-based) of the document.
    pub fn page(&mut self, i: usize, page: &PageContent) {
        // A table continued over the page before (its page marker waiting for what follows)
        // may go on over this one too: its markers keep waiting, as a paragraph of their own
        // they would part the table's pages (every other page joined).
        let table_open = self.open.is_empty()
            && self.last_table.is_some_and(|(at, _)| self.is_last(at))
            && self.only_pages_pending();
        if !self.pending.is_empty() && !table_open {
            self.close();
            self.write("");
        }
        if self.opts.paged {
            self.pending.push(Marker::Page(page.marker(i + 1)));
        }
        match page {
            // A listing's last page where the claims begin: its rows, then the rest as text.
            PageContent::Layout(l)
                if l.evidence.sequence_listing && l.text_blocks().next().is_some() =>
            {
                let mut rest = (*l).clone();
                let (rows, text): (Vec<Block>, _) = std::mem::take(&mut rest.body)
                    .into_iter()
                    .partition(|b| b.listing);
                self.listing(&rows);
                rest.body = text;
                rest.evidence.sequence_listing = false;
                self.layout(&rest, i == 0);
            }
            PageContent::Layout(l) => self.layout(l, i == 0),
            PageContent::Extracted(text) => {
                self.close();
                let text = sanitize(text.trim_end());
                if !text.trim().is_empty() {
                    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
                    self.write(&lines.join("\n"));
                }
            }
        }
    }

    /// The paragraphs, the footnotes and charts in their places.
    pub fn finish(mut self) -> Vec<Paragraph> {
        self.close();
        if !self.pending.is_empty() {
            self.write("");
        }
        for (at, note) in self.notes.into_iter().rev() {
            self.out.insert(at.min(self.out.len()), note);
        }
        self.out
    }

    /// Writes the paragraph still open.
    fn close(&mut self) {
        if !self.open.is_empty() {
            self.out.push(Paragraph::new(
                self.wording.paragraph(&self.open),
                std::mem::take(&mut self.open_markers),
            ));
            self.open.clear();
        }
    }

    /// Writes `text` as a paragraph of its own after the markers waiting; empty: the markers
    /// alone.
    fn write(&mut self, text: &str) {
        let lead = marks(self.pending.len());
        let text = if text.is_empty() || lead.is_empty() {
            lead + text
        } else {
            format!("{lead} {text}")
        };
        let markers = std::mem::take(&mut self.pending);
        self.out.push(Paragraph::new(text, markers));
    }

    /// Writes `lines` as they are between two markers, after the markers waiting.
    fn write_between(&mut self, begin: Marker, lines: &str, end: Marker) {
        self.pending.push(begin);
        let text = format!("{}\n{lines}\n{MARK}", marks(self.pending.len()));
        let mut markers = std::mem::take(&mut self.pending);
        markers.push(end);
        self.out.push(Paragraph::new(text, markers));
    }

    /// The text of paragraph `at`, written by `write_between`, open again before its end marker.
    fn reopened(&mut self, at: usize) -> &mut String {
        let text = &mut self.out[at].text;
        text.truncate(text.len() - MARK.len_utf8() - 1);
        text
    }

    /// Whether paragraph `at` is the last one written.
    fn is_last(&self, at: usize) -> bool {
        at + 1 == self.out.len()
    }

    fn only_pages_pending(&self) -> bool {
        self.pending.iter().all(|m| matches!(m, Marker::Page(_)))
    }

    /// Where a note goes: after the paragraph still open (it may run on past the note).
    fn note_place(&self) -> usize {
        self.out.len() + usize::from(!self.open.is_empty())
    }

    fn layout(&mut self, layout: &PageLayout, first_page: bool) {
        if layout.drawing.is_some() {
            self.sheet(layout);
        } else if layout.evidence.sequence_listing {
            self.listing(&layout.body);
        } else {
            self.text_page(layout, first_page);
        }
    }

    /// A drawing sheet in one line, and its charts.
    fn sheet(&mut self, layout: &PageLayout) {
        let Some(sheet) = &layout.drawing else { return };
        self.close();
        self.write(sanitize(&describe(sheet)).trim_end());
        for m in &layout.flowcharts {
            let (own, body) = figure_of_chart(m);
            let figure = own.or(sheet.figures.first().map(String::as_str));
            if let Some(chart) = self.charts.finish(body, figure) {
                self.out.extend(chart_paragraphs(own, chart));
            }
        }
    }

    /// A sequence listing's rows as one verbatim paragraph between its markers.
    fn listing(&mut self, blocks: &[Block]) {
        self.close();
        let rows: Vec<String> = blocks
            .iter()
            .flat_map(|b| &b.lines)
            .map(|l| sanitize(&l.text()))
            .collect();
        self.write_between(Marker::Sequences, &rows.join("\n"), Marker::EndSequences);
    }

    fn text_page(&mut self, layout: &PageLayout, first_page: bool) {
        let inserts = Inserts::of(layout, self.opts, &self.wording, self.mono_code, first_page);
        let mut written = Written {
            tables: vec![false; inserts.tables.len()],
            structures: vec![false; layout.structures.len()],
            latex: Vec::new(),
            formula: None,
        };
        for (bi, b) in layout.body.iter().enumerate() {
            if b.lines.is_empty() {
                continue;
            }
            self.pending.extend(b.column_label.map(Marker::Column));
            // A footnote at the end of the block leaves the flow (`footnotes`); not
            // in the bibliography, often set as small (`[1] S. Oney, …`).
            let k = if self.in_refs || !self.opts.kind.npl() {
                0
            } else {
                let height = layout.height as f32;
                footnotes::trailing(&b.lines, &inserts.blocks, inserts.body_size, height)
            };
            let (lines, note) = b.lines.split_at(b.lines.len() - k);
            self.left = column_left(layout, b);
            self.block(bi, lines, b.continues, &inserts, &mut written);
            if !note.is_empty() {
                self.footnote(note);
            }
        }
        // A flowchart on a page that is not a drawing sheet (NPL): after the
        // paragraph open at the end of the page, like a footnote.
        for m in &layout.flowcharts {
            let (own, body) = figure_of_chart(m);
            if let Some(chart) = self.charts.finish(body, own) {
                let at = self.note_place();
                let chart = chart_paragraphs(own, chart);
                self.notes.extend(chart.into_iter().map(|p| (at, p)));
            }
        }
    }

    /// A block's lines: text, heading, text, formula, text …; `continues`: the paragraph open
    /// runs on in it.
    fn block(
        &mut self,
        bi: usize,
        lines: &[Line],
        continues: bool,
        inserts: &Inserts,
        written: &mut Written,
    ) {
        let mut start = 0;
        for f in inserts.in_block(bi, lines) {
            if f.first > start {
                self.text(&lines[start..f.first], continues && start == 0);
            }
            self.close();
            // None for a formula picture after the block's last line.
            let of = lines.get(f.first..=f.last).unwrap_or_default();
            start = start.max(if f.what.takes_none() {
                f.first
            } else {
                f.last + 1
            });
            match f.what {
                What::Heading(k) => self.heading(k, of, written),
                What::Table(t) => {
                    if !std::mem::replace(&mut written.tables[t], true) {
                        self.table(&inserts.tables[t], of);
                    }
                }
                What::Structure(k) | What::LoneStructure(k) => {
                    if !std::mem::replace(&mut written.structures[k], true) {
                        self.structure(inserts.structure(k));
                    }
                }
                What::Code(r) => self.code(r, &inserts.code_text(bi, f.first, f.last)),
                What::Formula(r) => self.formula(r, inserts.formula(r), of, written),
                What::Picture(k) => {
                    self.pending.push(inserts.picture(k));
                    self.write("");
                }
            }
        }
        if lines.len() > start {
            self.text(&lines[start..], continues && start == 0);
        }
    }

    /// Running text; `continues`: it goes on with the paragraph open, if there is one.
    fn text(&mut self, lines: &[Line], continues: bool) {
        let first = &lines[0];
        let mut lines: Vec<String> = lines.iter().map(marked_line).collect();
        let m = marks(self.pending.len());
        if continues && let Some(prev) = self.open.last() {
            if !self.pending.is_empty() {
                lines[0] = place(prev.trim_end_matches([MARK, ' ']), &lines[0], &m);
            }
        } else {
            self.close();
            let depth = self.lists.depth(first, self.left).unwrap_or(0);
            let under = UNDER.to_string().repeat(depth);
            lines[0] = format!("{m} {under}{}", lines[0]).trim_start().to_string();
        }
        self.open_markers.append(&mut self.pending);
        self.open.extend(lines);
    }

    /// A heading, on one line.
    fn heading(&mut self, kind: sections::Kind, lines: &[Line], written: &mut Written) {
        self.in_refs |= kind == sections::Kind::References;
        written.formula = None;
        self.pending.push(kind.into());
        let text: Vec<String> = lines.iter().map(marked_line).collect();
        self.write(&text.join(" "));
    }

    /// A table, where its first line is; `lines`: those of the block that are its.
    fn table(&mut self, table: &tables::Table, lines: &[Line]) {
        let cols = table.rows[0].len();
        // Continued from the previous page (the paragraph just written is a table with as
        // many columns): its rows join it, and the page marker waits for what follows.
        // An HTML table takes any rows; a pipe table only rows without spanning cells.
        let html = |p: &Paragraph| p.text.contains("</table>");
        let before = self
            .last_table
            .filter(|&(at, n)| self.is_last(at) && n == cols && self.only_pages_pending())
            .filter(|&(at, _)| !tables::merged(table) || html(&self.out[at]));
        if let Some((at, _)) = before {
            if html(&self.out[at]) {
                // Into the HTML table, before its end.
                let rows = sanitize(&tables::html_rows(table, false));
                let text = &mut self.out[at].text;
                if let Some(end) = text.rfind("</table>") {
                    text.insert_str(end, &format!("{rows}\n"));
                }
            } else {
                self.add_rows(at, table);
            }
            return;
        }
        // A paragraph number printed left of the table's first row (KR: `[0043]` before
        // `탐지 작업 | 접근`): the paragraph that is the table, its number kept before it.
        let text = sanitize(&tables::table_text(table));
        let first = lines.first().map(marked_line).unwrap_or_default();
        if let Some(token) = first.split_whitespace().next()
            && numbering::label(token).is_some()
            && !text.contains(token)
        {
            self.write(token);
        }
        self.last_table = Some((self.out.len(), cols));
        self.write_between(Marker::Table, &text, Marker::EndTable);
    }

    /// The rows of a pipe table added to the one in paragraph `at`.
    fn add_rows(&mut self, at: usize, table: &tables::Table) {
        let rows = sanitize(&tables::pipe_table(table));
        let mut rows: Vec<&str> = rows.lines().collect();
        // Without the line under the header.
        if rows.len() > 1 {
            rows.remove(1);
        }
        let text = self.reopened(at);
        // A row cut by the page break: its rest joins the previous page's last row.
        let from = text.rfind('\n').map_or(0, |i| i + 1);
        if let Some(row) = tables::join_cut_row(&text[from..], &table.rows[0]) {
            text.truncate(from);
            *text += &sanitize(&row);
            rows.remove(0);
        }
        for row in rows {
            *text += "\n";
            *text += row;
        }
        *text += &format!("\n{MARK}");
    }

    /// A chemical structure, where its first line is. No label beside it: the one the sentence
    /// before it names (`… compound of formula (Ia).`).
    fn structure(&mut self, (label, smiles): (Option<String>, Option<String>)) {
        let label = label.or_else(|| self.out.last().and_then(|p| chem::named(&p.text)));
        self.pending.push(Marker::Structure(label, smiles));
        self.write("");
    }

    /// Lines of code region `r`. Continued from the previous block: before its end marker.
    /// Also from the previous page (ADR-0175): the listing just written, nothing after it but
    /// the page marker, which waits for what follows, as after a continued table; not after a
    /// listing that closed (its last line a bracket at the margin).
    fn code(&mut self, r: usize, lines: &str) {
        let before = self.open_code.filter(|&(open, at)| {
            self.is_last(at)
                && if self.pending.is_empty() {
                    r == open
                } else {
                    self.only_pages_pending() && !code_closed(&self.out[at].text)
                }
        });
        if let Some((_, at)) = before {
            *self.reopened(at) += &format!("\n{lines}\n{MARK}");
            self.open_code = Some((r, at));
        } else {
            self.open_code = Some((r, self.out.len()));
            self.write_between(Marker::Code, lines, Marker::EndCode);
        }
    }

    /// Lines of formula region `r`, kept as lines; read as LaTeX, its marker holds the whole
    /// formula and stands alone.
    fn formula(&mut self, r: usize, marker: Marker, lines: &[Line], written: &mut Written) {
        let read = matches!(marker, Marker::Formula(_, Some(_)));
        if read {
            if written.latex.contains(&r) {
                return;
            }
            written.latex.push(r);
        }
        let text: Vec<String> = lines.iter().map(marked_line).collect();
        let text = text.join("\n");
        // The same formula continued from the previous block: its lines join the paragraph
        // just written.
        if let Some((open, at)) = written.formula
            && r == open
            && self.is_last(at)
            && self.pending.is_empty()
        {
            self.out[at].text += &format!("\n{text}");
            return;
        }
        written.formula = Some((r, self.out.len()));
        self.pending.push(marker);
        self.write(if read { "" } else { &text });
    }

    /// A footnote, moved after the paragraph it interrupts. One without its own mark (`1`,
    /// `*`, `†`) continues the last one.
    fn footnote(&mut self, lines: &[Line]) {
        let lines: Vec<String> = lines.iter().map(|l| sanitize(&l.text())).collect();
        let text = self.wording.footnote(&lines);
        let at = self.note_place();
        let marked =
            text.starts_with(|c: char| c.is_ascii_digit() || "*†‡§¶[¹²³⁴⁵⁶⁷⁸⁹".contains(c));
        match self.notes.last_mut() {
            Some((a, note)) if *a == at && !marked => note.text += &format!(" {text}"),
            _ => self.notes.push((
                at,
                Paragraph::new(format!("{MARK} {text}"), vec![Marker::Footnote]),
            )),
        }
    }
}

/// Whether a code paragraph's listing has ended: its last line a closing bracket at the
/// margin (`}`, `]`, `};`), a whole JSON document or schema.
fn code_closed(text: &str) -> bool {
    text.lines()
        .rev()
        .map(|l| l.trim_end_matches(MARK).trim_end())
        .find(|l| !l.is_empty())
        .is_some_and(|l| matches!(l, "}" | "]" | "};"))
}
