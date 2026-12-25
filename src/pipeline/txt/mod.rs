//! The `.txt` output (ADR-0006, ADR-0032).
//!
//! Format: a first line `<!-- … -->` that declares the format (`declaration`), then one
//! line per paragraph, with hyphens at line ends rejoined and a blank line between
//! paragraphs. Page and column breaks are inline milestone markers where the page or
//! column begins (like TEI's `<pb/>` and `<cb/>`): `[[page N]]` with the printed page
//! number (`[[cover page k]]` for the unnumbered pages at the start of a numbered
//! document; else the physical index; ADR-0017, ADR-0027), and `[[col. N]]` on pages with
//! printed column numbers. A paragraph that runs over a page or column break stays whole
//! with the marker inside it, after the word a hyphen splits across the break
//! (`typically [[page 5]] include`), so line counts from the marker stay right. Line
//! numbers, running headers and footers are left out (ADR-0027). Born-digital pages go
//! through the same layout analysis from their own text (ADR-0015); only pages whose text
//! can't be mapped give the raw extraction, kept line by line.

mod declaration;
mod drawings;
mod rules;

pub use declaration::declaration;
pub use drawings::ChartRepair;
use drawings::{chart_paragraphs, describe, figure_of_chart};
use rules::*;

use crate::eval::dehyphenate_keeping;
use crate::pipeline::kind::Kind;
use crate::pipeline::layout::{PageLayout, digital::cjk, pages::PageNumber};
use crate::pipeline::repair::fixups;
use crate::pipeline::{
    content::chem, content::code, content::footnotes, content::formulas, content::sections,
    content::tables, patent::claims,
};

/// A page for the text writers: laid out (OCR'd or born-digital), or raw extracted text.
pub enum PageContent<'a> {
    Layout(&'a PageLayout),
    Extracted(&'a str),
}

impl PageContent<'_> {
    /// Marker text (`page 4`, `cover page 1`); the physical `index` (1-based) if the page
    /// has no number.
    pub fn marker(&self, index: usize) -> String {
        match self {
            PageContent::Layout(l) => l.page_label.as_ref().map(PageNumber::marker),
            PageContent::Extracted(_) => None,
        }
        .unwrap_or_else(|| format!("page {index}"))
    }
}

/// A sequence listing's rows as one verbatim paragraph between its markers, after the
/// markers waiting (`pending`, the page's).
fn listing_paragraph(
    blocks: &[crate::pipeline::layout::Block],
    pending: &mut Vec<Marker>,
) -> Paragraph {
    let rows: Vec<String> = blocks
        .iter()
        .flat_map(|b| &b.lines)
        .map(|l| sanitize(&l.text()))
        .collect();
    pending.push(Marker::Sequences);
    let mut markers = std::mem::take(pending);
    markers.push(Marker::EndSequences);
    Paragraph {
        text: format!("{}\n{}\n{MARK}", marks(markers.len() - 1), rows.join("\n")),
        markers,
        raw: false,
        office: false,
    }
}

/// Where formula pictures' indices start among the writer's region numbers (PLAN 53).
const PICTURE: usize = 1 << 30;

/// A page or column marker.
#[derive(Debug, PartialEq)]
pub enum Marker {
    /// `page 5`, `cover page 1`.
    Page(String),
    Column(u32),
    /// Where claim N begins (ADR-0043).
    Claim(u32),
    /// A claim set's dependencies follow (ADR-0043).
    ClaimTree,
    /// Where embodiment N is explained in detail (`patent::embodiments`).
    Embodiment(u32),
    /// A front page's bibliographic field and its INID code (`patent::inid`, PLAN 18).
    Inid(u32),
    /// A display formula, with its printed number (`pipeline::formulas`) and, with
    /// `--latex`, its LaTeX as read (`content::latex`).
    Formula(Option<String>, Option<String>),
    /// A footnote moved after the paragraph it interrupted (`pipeline::footnotes`).
    Footnote,
    /// Program code, verbatim, between these two (`pipeline::code`).
    Code,
    EndCode,
    /// A chemical structure drawn on the page, with its printed label (`content::chem`) and,
    /// with `--smiles`, its SMILES as read (`content::smiles`).
    Structure(Option<String>, Option<String>),
    /// A page of a sequence listing, a row a line, between these two
    /// (`content::sequences`, PLAN 38).
    Sequences,
    EndSequences,
    /// A ruled table as a pipe table, between these two (`pipeline::tables`).
    Table,
    EndTable,
    /// NPL headings (`pipeline::sections`).
    Section(Option<String>),
    Abstract,
    Keywords,
    References,
    Contents,
    /// The EPO's stamp on non-patent literature (`sections::epo_stamp`).
    Stamp,
}

impl From<sections::Kind> for Marker {
    fn from(k: sections::Kind) -> Marker {
        match k {
            sections::Kind::Section(n) => Marker::Section(n),
            sections::Kind::Abstract => Marker::Abstract,
            sections::Kind::Keywords => Marker::Keywords,
            sections::Kind::References => Marker::References,
            sections::Kind::Contents => Marker::Contents,
        }
    }
}

impl Marker {
    /// `[[page 5]]`, `[[cover page 1]]`, `[[col. 14]]`.
    pub fn text(&self) -> String {
        match self {
            Marker::Page(p) => format!("[[{p}]]"),
            Marker::Column(c) => format!("[[col. {c}]]"),
            Marker::Claim(n) => format!("[[claim {n}]]"),
            Marker::ClaimTree => "[[claim tree]]".into(),
            Marker::Embodiment(n) => format!("[[embodiment {n}]]"),
            Marker::Inid(n) => format!("[[INID {n:02}]]"),
            Marker::Formula(number, latex) => {
                let number = number
                    .as_ref()
                    .map(|n| format!(" ({n})"))
                    .unwrap_or_default();
                let latex = latex.as_ref().map(|l| format!(" {l}")).unwrap_or_default();
                format!("[[formula{number}]]{latex}")
            }
            Marker::Structure(label, smiles) => {
                // `(I)` is kept without its brackets, `f(1)` with them.
                let label = label
                    .as_ref()
                    .map(|l| {
                        if l.ends_with(')') {
                            format!(" {l}")
                        } else {
                            format!(" ({l})")
                        }
                    })
                    .unwrap_or_default();
                let smiles = smiles.as_ref().map(|s| format!(" {s}")).unwrap_or_default();
                format!("[[chemical structure{label}]]{smiles}")
            }
            Marker::Section(Some(n)) => format!("[[section {n}]]"),
            Marker::Section(None) => "[[section]]".into(),
            Marker::Abstract => "[[abstract]]".into(),
            Marker::Keywords => "[[keywords]]".into(),
            Marker::References => "[[references]]".into(),
            Marker::Contents => "[[contents]]".into(),
            Marker::Stamp => "[[epo stamp]]".into(),
            Marker::Footnote => "[[footnote]]".into(),
            Marker::Code => "[[code]]".into(),
            Marker::EndCode => "[[end code]]".into(),
            Marker::Sequences => "[[sequence listing]]".into(),
            Marker::EndSequences => "[[end sequence listing]]".into(),
            Marker::Table => "[[table]]".into(),
            Marker::EndTable => "[[end table]]".into(),
        }
    }
}

/// Stands for a marker inside paragraph text: a private-use character, removed from the
/// recognised text (`sanitize`).
const MARK: char = '\u{E000}';

/// A paragraph with its markers: `text` has one `MARK` per marker, in order. Laid-out
/// paragraphs are one line; a raw extraction keeps its line breaks.
#[derive(Debug, PartialEq)]
pub struct Paragraph {
    text: String,
    markers: Vec<Marker>,
    /// Written as is, unescaped (a mermaid code block, ADR-0042).
    raw: bool,
    /// From a page with an office form number (`patent::forms`): the patent rules leave it.
    office: bool,
}

impl Paragraph {
    /// The paragraph with each run of text passed through `text` (with whether it starts
    /// a line) and each marker through `marker`.
    pub fn render(
        &self,
        text: impl Fn(&str, bool) -> String,
        marker: impl Fn(&Marker) -> String,
    ) -> String {
        if self.raw {
            return self.text.clone();
        }
        // Code and tables are written as they are: no escaping.
        let verbatim = self.markers.contains(&Marker::Code)
            || self.markers.contains(&Marker::Table)
            || self.markers.contains(&Marker::Sequences);
        let mut out = String::new();
        let mut markers = self.markers.iter();
        for (i, line) in self.text.split('\n').enumerate() {
            if i > 0 {
                out.push('\n');
            }
            for (j, piece) in line.split(MARK).enumerate() {
                if j > 0 {
                    out += &markers.next().map(&marker).unwrap_or_default();
                }
                if !piece.is_empty() {
                    out += &if verbatim {
                        piece.to_string()
                    } else {
                        text(piece, j == 0)
                    };
                }
            }
        }
        out
    }
}

/// Recognised text with `MARK` removed and literal markers broken up (`[[page 5]]` →
/// `[ [page 5]]`), so every marker in the output is okra's.
fn sanitize(text: &str) -> String {
    let mut out = text.replace(MARK, "");
    for m in ["[[page ", "[[cover page ", "[[col. "] {
        out = out.replace(m, &format!("[ {}", &m[1..]));
    }
    out
}

/// Stand-ins for the marks of a marked-up document's words (PLAN phase 16, ADR-0139):
/// deleted text opens and closes, inserted text opens and closes. Written as `~~…~~` and
/// `<ins>…</ins>` by `finish_marks`, after Markdown's escaping.
const DEL_OPEN: char = '\u{E001}';
const DEL_CLOSE: char = '\u{E002}';
const INS_OPEN: char = '\u{E003}';
const INS_CLOSE: char = '\u{E004}';

/// A paragraph's text as the rules read it: without marker stand-ins.
fn visible_text(text: &str) -> String {
    text.chars()
        .filter(|&c| !matches!(c, MARK | DEL_OPEN | DEL_CLOSE | INS_OPEN | INS_CLOSE))
        .collect()
}

/// A line's text, its runs of struck or underlined words between stand-ins
/// (`content::redline`).
fn marked_line(l: &crate::pipeline::ocr::Line) -> String {
    use crate::pipeline::content::redline::Mark;
    if l.words.iter().all(|w| w.style.mark == Mark::Plain) {
        return sanitize(&l.text());
    }
    let close = |m: Mark| match m {
        Mark::Struck => Some(DEL_CLOSE),
        Mark::Underlined => Some(INS_CLOSE),
        Mark::Plain => None,
    };
    let mut out = String::new();
    let mut open = Mark::Plain;
    for w in &l.words {
        let m = w.style.mark;
        if m != open {
            out.extend(close(open));
        }
        if !out.is_empty() {
            out.push(' ');
        }
        if m != open {
            out.extend(match m {
                Mark::Struck => Some(DEL_OPEN),
                Mark::Underlined => Some(INS_OPEN),
                Mark::Plain => None,
            });
            open = m;
        }
        out += &sanitize(&w.text);
    }
    out.extend(close(open));
    out
}

/// The output with the stand-ins of struck and inserted text written out, a run broken by a
/// line or paragraph join joined again (`~~a~~ ~~b~~` → `~~a b~~`): `~~…~~` and
/// `<ins>…</ins>`, or CriticMarkup's `{--…--}` and `{++…++}` (`critic`). In an office or party
/// document they are formatting, not amendments (`kind`): `~~…~~` and `<u>…</u>`.
pub(crate) fn finish_marks(text: String, critic: bool, kind: Kind) -> String {
    if !text.contains([DEL_OPEN, INS_OPEN]) {
        return text;
    }
    let text = text
        .replace(&format!("{DEL_CLOSE} {DEL_OPEN}"), " ")
        .replace(&format!("{INS_CLOSE} {INS_OPEN}"), " ");
    let [del_open, del_close, ins_open, ins_close] = if kind == Kind::Office {
        ["~~", "~~", "<u>", "</u>"]
    } else if critic {
        ["{--", "--}", "{++", "++}"]
    } else {
        ["~~", "~~", "<ins>", "</ins>"]
    };
    text.replace(DEL_OPEN, del_open)
        .replace(DEL_CLOSE, del_close)
        .replace(INS_OPEN, ins_open)
        .replace(INS_CLOSE, ins_close)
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

/// `n` marks separated by spaces.
fn marks(n: usize) -> String {
    vec![MARK.to_string(); n].join(" ")
}

/// What the text files are made with: claim-tree charts (`mermaid`), and the document's kind,
/// which decides the heuristics run (`pipeline::kind`).
#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub mermaid: bool,
    pub kind: Kind,
    /// Struck and inserted text as CriticMarkup (`{--…--}`, `{++…++}`, ADR-0139).
    pub critic_markup: bool,
    /// Page markers (`[[page N]]`); a Word file has no pages (`docx`, ADR-0153).
    pub paged: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            mermaid: false,
            kind: Kind::Unknown,
            critic_markup: false,
            paged: true,
        }
    }
}

/// The document's description for the chart repairs: the words of its text pages, not of
/// its drawing sheets (their garbled words would vote for themselves).
pub fn description(pages: &[PageContent]) -> Vec<String> {
    pages
        .iter()
        .filter_map(|p| match p {
            PageContent::Layout(l) if l.drawing.is_none() => Some(
                l.body
                    .iter()
                    .flat_map(|b| &b.lines)
                    .map(|ln| ln.text())
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            PageContent::Extracted(t) => Some(t.to_string()),
            _ => None,
        })
        .collect()
}

/// The document's paragraphs in reading order, with continued blocks (over a column or
/// page break) joined to the paragraph they continue and hyphens at line ends rejoined.
/// Each page and column marker goes where its page or column starts: at the start of a
/// paragraph, inside a joined one, or after a word that the break splits (`place`).
/// A page without text gets a paragraph of just its marker.
pub fn paragraphs(pages: &[PageContent], opts: &Options) -> Vec<Paragraph> {
    let (mermaid, npl) = (opts.mermaid, opts.kind.npl());
    let description = if mermaid {
        description(pages)
    } else {
        Vec::new()
    };
    let repair = ChartRepair::new(&description);
    let mut out = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut markers: Vec<Marker> = Vec::new();
    let mut pending: Vec<Marker> = Vec::new();
    // Footnotes moved out of the flow, and where they go (index into `out`); none in the
    // bibliography.
    let mut notes: Vec<(usize, Paragraph)> = Vec::new();
    let mut in_refs = false;
    // The last table written (index into `out`, columns), for tables running on.
    let mut last_table: Option<(usize, usize)> = None;
    // The code listing last written (its region on its page, index into `out`), for a
    // listing running on in the next block or onto the next page (PLAN 24).
    let mut open_code: Option<(usize, usize)> = None;
    // Words written inside a line: a line-end hyphen is kept if the document writes the
    // hyphenated form more often than the joined one (ADR-0033).
    let lines: Vec<String> = pages
        .iter()
        .filter_map(|p| match p {
            PageContent::Layout(l) => Some(l),
            PageContent::Extracted(_) => None,
        })
        .flat_map(|l| l.body.iter().flat_map(|b| &b.lines))
        .map(|l| l.text())
        .collect();
    let counts = fixups::word_counts(lines.iter().map(String::as_str));
    // Korean words written within lines: where a line ends inside a word or between two.
    let hangul = fixups::hangul_words(lines.iter().map(String::as_str));
    // Word pairs written side by side: the evidence for splitting words OCR ran together.
    let pairs = crate::pipeline::repair::runtogether::pair_counts(lines.iter().map(String::as_str));
    // The document reads as chemistry (`mi.` after a number is `ml.` there).
    let chemistry = crate::pipeline::repair::superscripts::chemistry_page(
        lines.iter().flat_map(|l| l.split_whitespace()),
    );
    // How the document writes the R-group label R5 (`R⁵`), for `NHRS`.
    let r5_form = crate::pipeline::repair::groups::r5_form(&counts);
    // Monospace marks code unless the document is set mostly in it (decided once).
    let mono_code = code::mono_marks_code(
        pages
            .iter()
            .filter_map(|p| match p {
                PageContent::Layout(l) => Some(l),
                PageContent::Extracted(_) => None,
            })
            .flat_map(|l| {
                l.body
                    .iter()
                    .flat_map(|b| b.lines.iter().flat_map(|l| &l.words))
            }),
    );
    // Compounds by their halves only where compounds are hyphenated (English, French).
    let sample: String = lines
        .iter()
        .take(400)
        .map(|l| l.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let by_halves = hyphenates_compounds(&sample);
    let flush = |cur: &mut Vec<String>, markers: &mut Vec<Marker>, out: &mut Vec<Paragraph>| {
        if !cur.is_empty() {
            // Per paragraph too: an English B1 has German and French claims.
            let text = join_lines(cur, &hangul);
            let by_halves = by_halves && hyphenates_compounds(&text);
            let joined = dehyphenate_keeping(&text, |stem, next| {
                fixups::keep_hyphen(&counts, stem, next, by_halves)
            });
            let english = crate::pipeline::lang::latin_language(&joined)
                == Some(crate::pipeline::lang::Lang::Eng);
            let joined =
                crate::pipeline::repair::runtogether::repair(&joined, &counts, &pairs, english);
            // Misread letters in chemical names (and, in English, `i` for `l` in words).
            // `OKRA_NO_CHEMNAMES`: off, for measuring its cost (ADR-0119).
            let joined = if std::env::var_os("OKRA_NO_CHEMNAMES").is_some() {
                joined
            } else {
                crate::pipeline::repair::chemnames::repair(
                    &joined,
                    english.then_some(&counts),
                    chemistry,
                )
            };
            // Roman numerals of formula numbers and the like (`formula Vil`, `Chapter Il`).
            let joined = crate::pipeline::repair::roman::repair(&joined);
            // Formula leftovers in chemistry (`NHRS`, `NSO,R3`, `—A—-B`).
            let joined = if chemistry {
                crate::pipeline::repair::groups::repair(&joined, r5_form)
            } else {
                joined
            };
            out.push(Paragraph {
                text: joined.split_whitespace().collect::<Vec<_>>().join(" "),
                markers: std::mem::take(markers),
                raw: false,
                office: false,
            });
            cur.clear();
        }
    };
    let alone = |pending: &mut Vec<Marker>, out: &mut Vec<Paragraph>| {
        if !pending.is_empty() {
            out.push(Paragraph {
                text: marks(pending.len()),
                markers: std::mem::take(pending),
                raw: false,
                office: false,
            });
        }
    };
    for (i, page) in pages.iter().enumerate() {
        // A table continued over the page before (its page marker waiting for what follows)
        // may go on over this one too: its markers keep waiting, as a paragraph of their own
        // they would part the table's pages (every other page joined).
        let table_open = cur.is_empty()
            && last_table.is_some_and(|(at, _)| at + 1 == out.len())
            && pending.iter().all(|m| matches!(m, Marker::Page(_)));
        if !pending.is_empty() && !table_open {
            flush(&mut cur, &mut markers, &mut out);
            alone(&mut pending, &mut out);
        }
        if opts.paged {
            pending.push(Marker::Page(page.marker(i + 1)));
        }
        // A listing's last page where the claims begin: its rows, then the rest as text.
        let rest;
        let text_part;
        let page = match page {
            PageContent::Layout(layout)
                if layout.evidence.sequence_listing && layout.text_blocks().next().is_some() =>
            {
                let rows: Vec<crate::pipeline::layout::Block> =
                    layout.body.iter().filter(|b| b.listing).cloned().collect();
                flush(&mut cur, &mut markers, &mut out);
                out.push(listing_paragraph(&rows, &mut pending));
                let mut part = (*layout).clone();
                part.body = layout.text_blocks().cloned().collect();
                part.evidence.sequence_listing = false;
                rest = part;
                text_part = PageContent::Layout(&rest);
                &text_part
            }
            _ => page,
        };
        match page {
            PageContent::Layout(layout) if layout.drawing.is_some() => {
                flush(&mut cur, &mut markers, &mut out);
                let text = sanitize(&describe(layout.drawing.as_ref().unwrap()));
                out.push(Paragraph {
                    text: format!("{} {text}", marks(pending.len()))
                        .trim_end()
                        .to_string(),
                    markers: std::mem::take(&mut pending),
                    raw: false,
                    office: false,
                });
                let sheet_figure = layout
                    .drawing
                    .as_ref()
                    .and_then(|d| d.figures.first())
                    .map(String::as_str);
                for m in &layout.flowcharts {
                    let (own, body) = figure_of_chart(m);
                    let Some(chart) = repair.finish(body, own.or(sheet_figure)) else {
                        continue;
                    };
                    out.extend(chart_paragraphs(own, chart));
                }
            }
            PageContent::Layout(layout) if layout.evidence.sequence_listing => {
                flush(&mut cur, &mut markers, &mut out);
                out.push(listing_paragraph(&layout.body, &mut pending));
            }
            PageContent::Layout(layout) => {
                let blocks: Vec<&[crate::pipeline::ocr::Line]> =
                    layout.body.iter().map(|b| &b.lines[..]).collect();
                // The page's body text size (born-digital; 0 for OCR'd pages): the median.
                let mut sizes: Vec<f32> = blocks
                    .iter()
                    .flat_map(|b| b.iter().flat_map(|l| &l.words))
                    .map(|w| w.style.size)
                    .filter(|&s| s > 0.0)
                    .collect();
                sizes.sort_by(f32::total_cmp);
                let body = sizes.get(sizes.len() / 2).copied().unwrap_or(0.0);
                let regions = formulas::regions(&blocks);
                // Each region's LaTeX, when read (`--latex`; nothing to do without).
                let latex: Vec<Option<String>> = if layout.formulas.is_empty() {
                    Vec::new()
                } else {
                    crate::pipeline::content::latex::boxes(&blocks, &regions)
                        .iter()
                        .map(|b| {
                            crate::pipeline::content::latex::lookup(&layout.formulas, b)
                                .map(str::to_string)
                        })
                        .collect()
                };
                // Code regions, and each code line's text indented over its whole region.
                // None in an office or party document: a search opinion quotes the prior art
                // in Courier, which is no program code (owner), and an OCR'd letterhead's
                // `Paten,%{` no syntax.
                let office = opts.kind == Kind::Office;
                let code_region =
                    code::regions(&blocks, npl && !office, mono_code && !office, !office);
                let mut code_lines: std::collections::HashMap<(usize, usize), String> =
                    Default::default();
                {
                    let mut by_region: std::collections::BTreeMap<usize, Vec<(usize, usize)>> =
                        Default::default();
                    for (b, ls) in code_region.iter().enumerate() {
                        for (l, r) in ls.iter().enumerate() {
                            if let Some(r) = r {
                                by_region.entry(*r).or_default().push((b, l));
                            }
                        }
                    }
                    for at in by_region.values() {
                        let lines: Vec<&crate::pipeline::ocr::Line> =
                            at.iter().map(|&(b, l)| &blocks[b][l]).collect();
                        for (k, t) in at.iter().zip(code::text(&lines)) {
                            code_lines.insert(*k, sanitize(&t));
                        }
                    }
                }
                // Tables (not those that are mostly syntax code: those stay code blocks),
                // and which are written already.
                let page_tables: Vec<tables::Table> = layout
                    .tables
                    .iter()
                    .filter(|t| {
                        let inside: Vec<(usize, usize)> = blocks
                            .iter()
                            .enumerate()
                            .flat_map(|(b, ls)| {
                                ls.iter()
                                    .enumerate()
                                    .filter(|(_, l)| tables::holds(t, l))
                                    .map(move |(l, _)| (b, l))
                            })
                            .collect();
                        let code = inside
                            .iter()
                            .filter(|&&(b, l)| code_region[b][l].is_some())
                            .count();
                        2 * code <= inside.len()
                    })
                    .map(|t| unhyphen_cells(t, &counts, by_halves))
                    .collect();
                let page_tables: Vec<&tables::Table> = page_tables.iter().collect();
                let mut written = vec![false; page_tables.len()];
                // The formula region last written, and its paragraph (index into `out`).
                let mut open_formula: Option<(usize, usize)> = None;
                // Formula regions written as LaTeX: their other blocks are not written.
                let mut latex_written: Vec<usize> = Vec::new();
                // Lines of the page's chemical structures (atom labels, bonds read as
                // letters) and their labels: each structure written once, as a marker.
                let mut held: std::collections::HashMap<(usize, usize), usize> = Default::default();
                let mut labels: Vec<Option<String>> = vec![None; layout.structures.len()];
                for (bi, b) in layout.body.iter().enumerate() {
                    for (li, l) in b.lines.iter().enumerate() {
                        let s = &layout.structures;
                        if let Some(k) = s.iter().position(|s| chem::holds(s, l)) {
                            held.insert((bi, li), k);
                            // A label under a structure is its own (two compounds' labels
                            // read as one line); else the line's last word, as a label.
                            for w in &l.words {
                                if let (Some(j), Some(t)) =
                                    (chem::under(s, w), chem::label(&w.text))
                                {
                                    labels[j].get_or_insert(t);
                                }
                            }
                            if let Some(w) = l.words.last()
                                && chem::under(s, w).is_none()
                                && labels[k].is_none()
                            {
                                labels[k] = chem::label(&w.text);
                            }
                        } else if let Some(under) = l
                            .words
                            .iter()
                            .map(|w| Some((chem::under(s, w)?, chem::label(&w.text)?)))
                            .collect::<Option<Vec<_>>>()
                            .filter(|u| !u.is_empty())
                        {
                            // A line of labels under structures (`g(1)`, `e(1) f(1)`).
                            held.insert((bi, li), under[0].0);
                            for (j, t) in under {
                                labels[j].get_or_insert(t);
                            }
                        } else if let Some((k, label)) = s
                            .iter()
                            .enumerate()
                            .find_map(|(k, s)| chem::beside(s, l).map(|t| (k, t)))
                        {
                            held.insert((bi, li), k);
                            if let Some(label) = label {
                                labels[k].get_or_insert(label);
                            }
                        } else if let Some(k) = chem::junk_in(s, l) {
                            held.insert((bi, li), k);
                        }
                    }
                }
                // A structure without a line of its own: before the first line below its
                // top in its column (reading order), a marker that takes no line.
                let mut orphans: std::collections::HashMap<(usize, usize), Vec<usize>> =
                    Default::default();
                // Not on a document's first page: its office logo and its abstract's drawing
                // pass for structures there (FR 3 143 390 A1, HK 40068085 A's network).
                for k in 0..layout.structures.len() {
                    if i == 0 || held.values().any(|&j| j == k) {
                        continue;
                    }
                    let s = &layout.structures[k];
                    let at = layout.body.iter().enumerate().find_map(|(bi, b)| {
                        let li = b.lines.iter().position(|l| chem::before(s, l))?;
                        Some((bi, li))
                    });
                    if let Some(at) = at {
                        orphans.entry(at).or_default().push(k);
                    }
                }
                // Formula pictures (PLAN 53): a marker that takes no line, before the nearest
                // line below the picture over its columns.
                let mut pictures_at: std::collections::HashMap<(usize, usize), Vec<usize>> =
                    Default::default();
                for (k, p) in layout.pictures.iter().enumerate() {
                    let at = layout
                        .body
                        .iter()
                        .enumerate()
                        .flat_map(|(bi, b)| {
                            b.lines.iter().enumerate().map(move |(li, l)| (bi, li, l))
                        })
                        .filter_map(|(bi, li, l)| {
                            let y0 = l.words.first()?.y0;
                            let over = l.words.iter().any(|w| w.x0 < p.bbox[2] && w.x1 > p.bbox[0]);
                            (y0 >= p.bbox[3] - 2.0 && over).then_some((y0, (bi, li)))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(_, at)| at)
                        // None below (the page's foot): after the lowest line above it.
                        .or_else(|| {
                            layout
                                .body
                                .iter()
                                .enumerate()
                                .filter_map(|(bi, b)| {
                                    let y1 = b
                                        .lines
                                        .last()?
                                        .words
                                        .iter()
                                        .map(|w| w.y1)
                                        .fold(f32::MIN, f32::max);
                                    let over = b
                                        .lines
                                        .iter()
                                        .flat_map(|l| &l.words)
                                        .any(|w| w.x0 < p.bbox[2] && w.x1 > p.bbox[0]);
                                    (y1 <= p.bbox[1] + 2.0 && over)
                                        .then_some((y1, (bi, b.lines.len())))
                                })
                                .max_by(|a, b| a.0.total_cmp(&b.0))
                                .map(|(_, at)| at)
                        });
                    if let Some(at) = at {
                        pictures_at.entry(at).or_default().push(k);
                    }
                }
                let mut drawn = vec![false; layout.structures.len()];
                for (bi, b) in layout.body.iter().enumerate() {
                    if b.lines.is_empty() {
                        continue;
                    }
                    pending.extend(b.column_label.map(Marker::Column));
                    // A footnote at the end of the block leaves the flow (`footnotes`); not
                    // in the bibliography, often set as small (`[1] S. Oney, …`).
                    let k = if in_refs || !npl {
                        0
                    } else {
                        footnotes::trailing(&b.lines, &blocks, body, layout.height as f32)
                    };
                    let all = &b.lines[..b.lines.len() - k];
                    // Headings and display formulas split the block: text, heading, text,
                    // formula, text … (a formula overlapping a heading is not one).
                    // NPL headings (not in patents: their headings are plain text).
                    let heads = if npl {
                        sections::headings(all, body)
                    } else {
                        Vec::new()
                    };
                    let mut found: Vec<(usize, usize, Marker, Option<usize>)> = heads
                        .iter()
                        .map(|(f, l, k)| (*f, *l, Marker::from(k.clone()), None))
                        .collect();
                    // Tables first, then code: their lines are neither headings nor formulas.
                    let mut l = 0;
                    while l < all.len() {
                        let Some(t) = page_tables.iter().position(|t| tables::holds(t, &all[l]))
                        else {
                            l += 1;
                            continue;
                        };
                        let first = l;
                        while l + 1 < all.len() && tables::holds(page_tables[t], &all[l + 1]) {
                            l += 1;
                        }
                        found.retain(|(a, z, ..)| *z < first || *a > l);
                        found.push((first, l, Marker::Table, Some(t)));
                        l += 1;
                    }
                    let in_table = |a: usize, z: usize| {
                        (a..=z).any(|i| page_tables.iter().any(|t| tables::holds(t, &all[i])))
                    };
                    // Structures next: their lines are no code, formula or heading.
                    let mut l = 0;
                    while l < all.len() {
                        let Some(&k) = held.get(&(bi, l)) else {
                            l += 1;
                            continue;
                        };
                        let first = l;
                        while l + 1 < all.len() && held.get(&(bi, l + 1)) == Some(&k) {
                            l += 1;
                        }
                        if !in_table(first, l) {
                            found.retain(|(a, z, ..)| *z < first || *a > l);
                            let smiles = layout.structures[k].smiles.clone();
                            let marker = Marker::Structure(labels[k].clone(), smiles);
                            found.push((first, l, marker, Some(k)));
                        }
                        l += 1;
                    }
                    for l in 0..all.len() {
                        for &k in orphans.get(&(bi, l)).into_iter().flatten() {
                            let smiles = layout.structures[k].smiles.clone();
                            found.push((l, l, Marker::Structure(None, smiles), Some(k)));
                        }
                    }
                    let in_structure =
                        |a: usize, z: usize| (a..=z).any(|i| held.contains_key(&(bi, i)));
                    let mut l = 0;
                    while l < all.len() {
                        let Some(r) = code_region[bi][l] else {
                            l += 1;
                            continue;
                        };
                        let first = l;
                        while l + 1 < all.len() && code_region[bi][l + 1] == Some(r) {
                            l += 1;
                        }
                        if !in_table(first, l) && !in_structure(first, l) {
                            found.retain(|(a, z, ..)| *z < first || *a > l);
                            found.push((first, l, Marker::Code, Some(r)));
                        }
                        l += 1;
                    }
                    let in_code =
                        |a: usize, z: usize| (a..=z).any(|i| code_region[bi][i].is_some());
                    // Formula lines: runs of the page's formula regions in this block.
                    let mut l = 0;
                    while l < all.len() {
                        let Some(r) = regions.region[bi][l] else {
                            l += 1;
                            continue;
                        };
                        let first = l;
                        while l + 1 < all.len() && regions.region[bi][l + 1] == Some(r) {
                            l += 1;
                        }
                        // Not in office and party documents: a form's or receipt's `=` lines
                        // (`CN=Akemi Yamazaki 12413`) passed for formulas (owner).
                        if !heads.iter().any(|(a, z, _)| first <= *z && *a <= l)
                            && !in_code(first, l)
                            && !in_table(first, l)
                            && !in_structure(first, l)
                            && opts.kind != Kind::Office
                        {
                            let number = regions.numbers[r].clone();
                            let read = latex.get(r).cloned().flatten();
                            found.push((first, l, Marker::Formula(number, read), Some(r)));
                        }
                        l += 1;
                    }
                    // Formula pictures, after the rest: they take no line (one after the
                    // block's last line stands at its end).
                    for l in 0..=b.lines.len() {
                        for &k in pictures_at.get(&(bi, l)).into_iter().flatten() {
                            let p = &layout.pictures[k];
                            let marker = Marker::Formula(p.number.clone(), p.latex.clone());
                            let l = l.min(all.len());
                            found.push((l, l, marker, Some(PICTURE + k)));
                        }
                    }
                    // An orphan structure or a formula picture first among entries at its
                    // line (it takes none).
                    let orphan = |m: &Marker, r: Option<usize>| match m {
                        Marker::Structure(..) => r.is_some_and(|k| !held.values().any(|&j| j == k)),
                        Marker::Formula(..) => r.is_some_and(|r| r >= PICTURE),
                        _ => false,
                    };
                    found.sort_by_key(|(f, _, m, r)| (*f, !orphan(m, *r)));
                    let mut start = 0;
                    for f in found.into_iter().map(Some).chain([None]) {
                        let end = f.as_ref().map_or(all.len(), |f| f.0);
                        if end > start {
                            let mut lines: Vec<String> =
                                all[start..end].iter().map(marked_line).collect();
                            let m = marks(pending.len());
                            if start == 0 && b.continues && !cur.is_empty() {
                                if !pending.is_empty() {
                                    let prev =
                                        cur.last().map_or("", |l| l.trim_end_matches([MARK, ' ']));
                                    lines[0] = place(prev, &lines[0], &m);
                                }
                            } else {
                                flush(&mut cur, &mut markers, &mut out);
                                lines[0] = format!("{m} {}", lines[0]).trim_start().to_string();
                            }
                            markers.append(&mut pending);
                            cur.extend(lines);
                        }
                        if let Some((first, last, marker, region)) = f {
                            in_refs |= marker == Marker::References;
                            flush(&mut cur, &mut markers, &mut out);
                            // None for a formula picture after the block's last line.
                            let text: Vec<String> = all
                                .get(first..=last)
                                .unwrap_or_default()
                                .iter()
                                .map(marked_line)
                                .collect();
                            if marker == Marker::Table {
                                // Written once, where its first line is; its other lines go.
                                let t = region.unwrap_or(0);
                                let cols = page_tables[t].rows[0].len();
                                // Continued from the previous page (the paragraph just
                                // written is a table with as many columns): its rows join
                                // it, and the page marker waits for what follows.
                                let continued = !written[t]
                                    && last_table.is_some_and(|(at, n)| {
                                        at + 1 == out.len() && n == cols && cur.is_empty()
                                    })
                                    && pending.iter().all(|m| matches!(m, Marker::Page(_)))
                                    // An HTML table takes any rows; a pipe table only
                                    // rows without spanning cells.
                                    && (!tables::merged(page_tables[t])
                                        || last_table
                                            .is_some_and(|(at, _)| out[at].text.contains("</table>")));
                                if continued {
                                    written[t] = true;
                                    let (at, _) = last_table.unwrap();
                                    if out[at].text.contains("</table>") {
                                        // Into the HTML table, before its end.
                                        let rows =
                                            sanitize(&tables::html_rows(page_tables[t], false));
                                        let text = &mut out[at].text;
                                        if let Some(end) = text.rfind("</table>") {
                                            text.insert_str(end, &format!("{rows}\n"));
                                        }
                                    } else {
                                        let mut rows: Vec<String> =
                                            sanitize(&tables::pipe_table(page_tables[t]))
                                                .lines()
                                                .enumerate()
                                                .filter(|(i, _)| *i != 1)
                                                .map(|(_, l)| l.to_string())
                                                .collect();
                                        let text = &mut out[at].text;
                                        text.truncate(text.len() - MARK.len_utf8() - 1);
                                        // A row cut by the page break: its rest joins the
                                        // previous page's last row.
                                        let from = text.rfind('\n').map_or(0, |i| i + 1);
                                        if let Some(row) = tables::join_cut_row(
                                            &text[from..],
                                            &page_tables[t].rows[0],
                                        ) {
                                            text.truncate(from);
                                            *text += &sanitize(&row);
                                            rows.remove(0);
                                        }
                                        if !rows.is_empty() {
                                            *text += &format!("\n{}", rows.join("\n"));
                                        }
                                        *text += &format!("\n{MARK}");
                                    }
                                } else if !written[t] {
                                    written[t] = true;
                                    // A paragraph number printed left of the table's first
                                    // row (KR: `[0043]` before `탐지 작업 | 접근`): the
                                    // paragraph that is the table, its number kept before it.
                                    let table = sanitize(&tables::table_text(page_tables[t]));
                                    if let Some(token) = text[0].split_whitespace().next()
                                        && crate::pipeline::patent::numbering::label(token)
                                            .is_some()
                                        && !table.contains(token)
                                    {
                                        let m = marks(pending.len());
                                        out.push(Paragraph {
                                            text: format!("{m} {token}").trim_start().to_string(),
                                            markers: std::mem::take(&mut pending),
                                            raw: false,
                                            office: false,
                                        });
                                    }
                                    last_table = Some((out.len(), cols));
                                    pending.push(Marker::Table);
                                    let mut markers = std::mem::take(&mut pending);
                                    markers.push(Marker::EndTable);
                                    out.push(Paragraph {
                                        text: format!(
                                            "{}\n{table}\n{MARK}",
                                            marks(markers.len() - 1),
                                        ),
                                        markers,
                                        raw: false,
                                        office: false,
                                    });
                                }
                                start = last + 1;
                                continue;
                            }
                            if let Marker::Structure(..) = marker {
                                // Written once, where its first line is; its other lines go.
                                let takes_none = orphan(&marker, region);
                                let k = region.unwrap_or(0);
                                if !drawn[k] {
                                    drawn[k] = true;
                                    // No label beside it: the one the sentence before it
                                    // names (`… compound of formula (Ia).`).
                                    let marker = match marker {
                                        Marker::Structure(None, smiles) => Marker::Structure(
                                            out.last().and_then(|p| chem::named(&p.text)),
                                            smiles,
                                        ),
                                        m => m,
                                    };
                                    pending.push(marker);
                                    out.push(Paragraph {
                                        text: marks(pending.len()),
                                        markers: std::mem::take(&mut pending),
                                        raw: false,
                                        office: false,
                                    });
                                }
                                start = if takes_none { first } else { last + 1 };
                                continue;
                            }
                            if marker == Marker::Code {
                                let lines: Vec<String> = (first..=last)
                                    .map(|i| code_lines[&(bi, i)].clone())
                                    .collect();
                                // Continued from the previous block: before its end marker.
                                // Also from the previous page (ADR-0175): the listing just
                                // written, nothing after it but the page marker, which waits
                                // for what follows, as after a continued table; not after a
                                // listing that closed (its last line a bracket at the margin).
                                let continued = open_code.is_some_and(|(open, at)| {
                                    at + 1 == out.len()
                                        && if pending.is_empty() {
                                            region == Some(open)
                                        } else {
                                            pending.iter().all(|m| matches!(m, Marker::Page(_)))
                                                && !code_closed(&out[at].text)
                                        }
                                });
                                if let (true, Some((_, at))) = (continued, open_code) {
                                    let t = &mut out[at].text;
                                    t.truncate(t.len() - MARK.len_utf8() - 1);
                                    *t += &format!("\n{}\n{MARK}", lines.join("\n"));
                                    open_code = region.map(|r| (r, at));
                                } else {
                                    open_code = region.map(|r| (r, out.len()));
                                    pending.push(Marker::Code);
                                    let mut markers = std::mem::take(&mut pending);
                                    markers.push(Marker::EndCode);
                                    out.push(Paragraph {
                                        text: format!(
                                            "{}\n{}\n{MARK}",
                                            marks(markers.len() - 1),
                                            lines.join("\n")
                                        ),
                                        markers,
                                        raw: false,
                                        office: false,
                                    });
                                }
                                start = last + 1;
                                continue;
                            }
                            // A formula picture: its marker alone, the line stays to be written.
                            if orphan(&marker, region) {
                                pending.push(marker);
                                out.push(Paragraph {
                                    text: marks(pending.len()),
                                    markers: std::mem::take(&mut pending),
                                    raw: false,
                                    office: false,
                                });
                                start = first;
                                continue;
                            }
                            if let (Some(r), Marker::Formula(_, Some(_))) = (region, &marker) {
                                if latex_written.contains(&r) {
                                    start = last + 1;
                                    continue;
                                }
                                latex_written.push(r);
                            }
                            // The same formula continued from the previous block: its lines
                            // join the formula paragraph just written.
                            if let (Some(r), Some((open, at))) = (region, open_formula)
                                && r == open
                                && at + 1 == out.len()
                                && pending.is_empty()
                            {
                                // Read as LaTeX: the marker holds the whole formula.
                                if !matches!(
                                    out[at].markers.last(),
                                    Some(Marker::Formula(_, Some(_)))
                                ) {
                                    out[at].text = format!("{}\n{}", out[at].text, text.join("\n"));
                                }
                                start = last + 1;
                                continue;
                            }
                            open_formula = region.map(|r| (r, out.len()));
                            // A formula keeps its lines; a heading is one line.
                            let sep = if matches!(marker, Marker::Formula(..)) {
                                "\n"
                            } else {
                                " "
                            };
                            // A formula read as LaTeX: its marker alone, without its OCR'd lines.
                            let read = matches!(marker, Marker::Formula(_, Some(_)));
                            pending.push(marker);
                            out.push(Paragraph {
                                text: if read {
                                    marks(pending.len())
                                } else {
                                    format!("{} {}", marks(pending.len()), text.join(sep))
                                },
                                markers: std::mem::take(&mut pending),
                                raw: false,
                                office: false,
                            });
                            start = last + 1;
                        }
                    }
                    if k > 0 {
                        let lines: Vec<String> = b.lines[b.lines.len() - k..]
                            .iter()
                            .map(|l| sanitize(&l.text()))
                            .collect();
                        let text =
                            dehyphenate_keeping(&join_lines(&lines, &hangul), |stem, next| {
                                fixups::keep_hyphen(&counts, stem, next, by_halves)
                            });
                        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                        // After the paragraph still open (it may run on past the note). A
                        // note without its own mark (`1`, `*`, `†`) continues the last one.
                        let at = out.len() + usize::from(!cur.is_empty());
                        let marked = text.starts_with(|c: char| {
                            c.is_ascii_digit() || "*†‡§¶[¹²³⁴⁵⁶⁷⁸⁹".contains(c)
                        });
                        match notes.last_mut() {
                            Some((a, note)) if *a == at && !marked => {
                                note.text = format!("{} {text}", note.text);
                            }
                            _ => notes.push((
                                at,
                                Paragraph {
                                    text: format!("{} {text}", marks(1)),
                                    markers: vec![Marker::Footnote],
                                    raw: false,
                                    office: false,
                                },
                            )),
                        }
                    }
                }
                // A flowchart on a page that is not a drawing sheet (NPL): after the
                // paragraph open at the end of the page, like a footnote.
                for m in &layout.flowcharts {
                    let (own, body) = figure_of_chart(m);
                    let Some(chart) = repair.finish(body, own) else {
                        continue;
                    };
                    for p in chart_paragraphs(own, chart) {
                        notes.push((out.len() + usize::from(!cur.is_empty()), p));
                    }
                }
            }
            PageContent::Extracted(text) => {
                flush(&mut cur, &mut markers, &mut out);
                let text = sanitize(text.trim_end());
                if text.trim().is_empty() {
                    continue;
                }
                let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
                out.push(Paragraph {
                    text: format!("{} {}", marks(pending.len()), lines.join("\n")),
                    markers: std::mem::take(&mut pending),
                    raw: false,
                    office: false,
                });
            }
        }
    }
    flush(&mut cur, &mut markers, &mut out);
    alone(&mut pending, &mut out);
    for (at, note) in notes.into_iter().rev() {
        out.insert(at.min(out.len()), note);
    }
    if npl {
        tag_run_in(&mut out);
    }
    // Paragraphs of pages that carry an office form number (a communication's or form's
    // pages in a bundle, a cover form) are left by the patent rules: marked to skip while
    // they run (owner).
    let office_pages: Vec<bool> = pages
        .iter()
        .map(|p| matches!(p, PageContent::Layout(l) if l.evidence.form.is_some()))
        .collect();
    if office_pages.iter().any(|&o| o) {
        let mut page = 0usize;
        for p in out.iter_mut() {
            // The page a paragraph starts on: its leading page marker, else the page before.
            let leading =
                p.text.starts_with(MARK) && matches!(p.markers.first(), Some(Marker::Page(_)));
            let pages_in = p
                .markers
                .iter()
                .filter(|m| matches!(m, Marker::Page(_)))
                .count();
            let start = if leading {
                page
            } else {
                page.saturating_sub(1)
            };
            if office_pages.get(start).copied().unwrap_or(false) && !p.raw {
                p.office = true;
                p.raw = true;
            }
            page += pages_in;
        }
    }
    // An office or party document with a claims heading (a reply carrying amended claims:
    // `Claims 1. A … (paragraphs [0322]-[0325])`, WOREPLY) gets the claim rules only; a
    // communication's numbered points have no such heading.
    let claims_heading = opts.kind == Kind::Office
        && out
            .iter()
            .any(|p| !p.raw && claims::is_heading(&visible_text(&p.text)));
    if claims_heading {
        join_lone_labels(&mut out);
        split_run_together_claims(&mut out);
        tag_claims(&mut out, mermaid);
    }
    if opts.kind.patent() {
        join_lone_labels(&mut out);
        restore_label_brackets(&mut out);
        split_damaged_labels(&mut out);
        split_run_together_claims(&mut out);
        split_trailing_headlines(&mut out);
        tag_claims(&mut out, mermaid);
        tag_embodiments(&mut out);
        tag_inid(&mut out);
    }
    for p in out.iter_mut().filter(|p| p.office) {
        p.raw = false;
    }
    if opts.kind == Kind::Office || out.iter().any(|p| p.office) {
        communication_sections(&mut out, opts.kind == Kind::Office);
    }
    out
}

/// CJK punctuation that ends a clause or closes a bracket: a break after it is not inside
/// a word.
const CJK_BREAK: &[char] = &[
    '。', '、', '，', '；', '：', '！', '？', '）', '」', '』', '】', '．', '〕',
];

/// `first`, the first line of a block that continues the paragraph ending in line `prev`,
/// with the marks `m`: at the start, or, if the break splits a word (a hyphen, or a CJK
/// character on both sides), after that word, so the word stays whole. In unspaced CJK
/// text the word runs to the next space or clause punctuation.
fn place(prev: &str, first: &str, m: &str) -> String {
    let hyphen = prev.ends_with(['-', '–']);
    let cjk_split = prev
        .chars()
        .last()
        .is_some_and(|c| cjk(c) && !CJK_BREAK.contains(&c))
        && first.chars().next().is_some_and(cjk);
    if !(hyphen || cjk_split) {
        return format!("{m} {first}");
    }
    let end = first
        .char_indices()
        .find_map(|(i, c)| {
            if c.is_whitespace() {
                Some(i)
            } else if CJK_BREAK.contains(&c) {
                Some(i + c.len_utf8())
            } else {
                None
            }
        })
        .unwrap_or(first.len());
    let (word, rest) = first.split_at(end);
    format!("{word} {m} {}", rest.trim_start())
        .trim_end()
        .to_string()
}

/// Joins a paragraph's lines with line breaks, except between two CJK characters, which
/// are written without a space (Chinese and Japanese don't separate words); between two
/// Hangul syllables, Korean words being separated by spaces, as the document's own words
/// (`hangul`, `fixups::hangul_space`) say.
fn join_lines(lines: &[String], hangul: &fixups::HangulWords) -> String {
    let mut out = String::new();
    for l in lines {
        let cjk_break = out.chars().last().is_some_and(cjk)
            && l.chars().next().is_some_and(cjk)
            && !(out
                .chars()
                .last()
                .is_some_and(|c| ('\u{AC00}'..='\u{D7AF}').contains(&c))
                && fixups::hangul_space(
                    out.split_whitespace().last().unwrap_or(""),
                    l.split_whitespace().next().unwrap_or(""),
                    hangul,
                ));
        if !out.is_empty() && !cjk_break {
            out.push('\n');
        }
        out += l;
    }
    out
}

/// A table's cells with the words hyphenated at a line end inside a cell joined (`clas-
/// sification` → `classification`), as in running text (`fixups::keep_hyphen`: a hyphen the
/// document writes inside lines stays, `time-varying`); not before a conjunction (`pre- and
/// post-treatment`).
fn unhyphen_cells(
    t: &tables::Table,
    counts: &std::collections::HashMap<String, usize>,
    by_halves: bool,
) -> tables::Table {
    const CONJUNCTIONS: [&str; 8] = ["and", "or", "und", "oder", "bis", "et", "ou", "to"];
    let fix = |cell: &String| -> String {
        let words: Vec<&str> = cell.split(' ').collect();
        let mut out = String::new();
        let mut i = 0;
        while i < words.len() {
            let w = words[i];
            let next = words.get(i + 1).copied().unwrap_or("");
            let stem = w.strip_suffix('-').unwrap_or("");
            let split = stem.chars().last().is_some_and(char::is_alphabetic)
                && next.chars().next().is_some_and(char::is_lowercase)
                && !CONJUNCTIONS.contains(&next);
            if !out.is_empty() {
                out.push(' ');
            }
            if split {
                // In an address the hyphen is the address's own (`www.brenda- enzymes.org`).
                let address = stem.contains(['.', '/', '@']) || next.contains(['/', '@']);
                let keep = address || fixups::keep_hyphen(counts, stem, next, by_halves);
                out.push_str(stem);
                if keep {
                    out.push('-');
                }
                out.push_str(next);
                i += 2;
            } else {
                out.push_str(w);
                i += 1;
            }
        }
        out
    };
    tables::Table {
        rows: t.rows.iter().map(|r| r.iter().map(fix).collect()).collect(),
        ..t.clone()
    }
}

/// Whether `text` is in a language that hyphenates compounds (English, French), not one
/// that writes them joined (German): the condition for `fixups::keep_hyphen`'s halves rule.
fn hyphenates_compounds(text: &str) -> bool {
    use crate::pipeline::lang::{Lang, latin_language};
    matches!(latin_language(text), Some(Lang::Eng | Lang::Fra))
}

/// The `.txt` file for the PDF named `source`.
pub fn render(pages: &[PageContent], source: &str, opts: &Options) -> String {
    let paragraphs = paragraphs(pages, opts);
    let mut out = declaration(source, &paragraphs, false) + "\n\n";
    for p in paragraphs {
        out += &p.render(|t, _| t.to_string(), Marker::text);
        out += "\n\n";
    }
    finish_marks(out, opts.critic_markup, opts.kind)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::pipeline::layout::{Block, Evidence};
    use crate::pipeline::ocr::{Line, Word};

    #[test]
    fn struck_and_inserted_runs() {
        use crate::pipeline::content::redline::Mark;
        let w = |t: &str, mark: Mark| crate::pipeline::ocr::Word {
            text: t.into(),
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
            style: crate::pipeline::ocr::Style {
                mark,
                ..Default::default()
            },
        };
        let line = crate::pipeline::ocr::Line {
            words: vec![
                w("view", Mark::Plain),
                w("and", Mark::Struck),
                w("vice", Mark::Struck),
                w("or", Mark::Underlined),
                w("the", Mark::Underlined),
                w("display", Mark::Plain),
            ],
        };
        let text = marked_line(&line);
        assert_eq!(visible_text(&text), "view and vice or the display");
        assert_eq!(
            finish_marks(text.clone(), false, Kind::Patent),
            "view ~~and vice~~ <ins>or the</ins> display"
        );
        assert_eq!(
            finish_marks(text.clone(), true, Kind::Patent),
            "view {--and vice--} {++or the++} display"
        );
        // An examiner's emphasis and a feature struck out: formatting, whatever the setting.
        for critic in [false, true] {
            assert_eq!(
                finish_marks(text.clone(), critic, Kind::Office),
                "view ~~and vice~~ <u>or the</u> display"
            );
        }
    }

    #[test]
    fn words_hyphenated_inside_cells_join() {
        let t = tables::Table {
            bbox: [0.0; 4],
            rows: vec![vec![
                "clas- sification".to_string(),
                "time- varying signal".into(),
                "pre- and post-treatment".into(),
                "www.brenda- enzymes.org".into(),
            ]],
            from_image: false,
            spans: vec![vec![1, 1, 1, 1]],
        };
        let counts: std::collections::HashMap<String, usize> =
            [("time-varying".to_string(), 3)].into_iter().collect();
        let fixed = unhyphen_cells(&t, &counts, true);
        assert_eq!(
            fixed.rows[0],
            [
                "classification",
                "time-varying signal",
                "pre- and post-treatment",
                "www.brenda-enzymes.org"
            ]
        );
    }

    pub fn line(words: &[&str]) -> Line {
        Line {
            words: words
                .iter()
                .map(|t| Word {
                    text: t.to_string(),
                    x0: 0.0,
                    y0: 0.0,
                    x1: 1.0,
                    y1: 1.0,
                    style: Default::default(),
                })
                .collect(),
        }
    }

    pub fn block(lines: Vec<Line>, continues: bool, column_label: Option<u32>) -> Block {
        Block {
            listing: false,
            lines,
            continues,
            column_label,
        }
    }

    pub fn layout(body: Vec<Block>, page_label: Option<&str>) -> PageLayout {
        PageLayout {
            width: 1,
            height: 1,
            body,
            removed: vec![line(&["35"])],
            header: vec![],
            footer: vec![],
            page_label: page_label.map(|n| PageNumber::Printed(n.into())),
            evidence: Evidence::default(),
            drawing: None,
            flowcharts: Vec::new(),
            tables: Vec::new(),
            structures: Vec::new(),
            formulas: Vec::new(),
            pictures: Vec::new(),
        }
    }

    /// The text after the declaration line.
    fn body(pages: &[PageContent]) -> String {
        let out = render(pages, "X.pdf", &Options::default());
        let (first, rest) = out.split_once("\n\n").unwrap();
        assert!(first.starts_with("<!-- X.pdf as text, by okra ") && first.ends_with(" -->"));
        rest.to_string()
    }

    #[test]
    fn paragraphs_are_joined_and_pages_marked() {
        let page = layout(
            vec![
                block(
                    vec![
                        line(&["[0012]", "The", "embodi-"]),
                        line(&["ment", "works"]),
                    ],
                    false,
                    None,
                ),
                block(vec![line(&["across", "columns."])], true, None),
                block(vec![line(&["Next."])], false, None),
            ],
            Some("7"),
        );
        assert_eq!(
            body(&[
                PageContent::Layout(&page),
                PageContent::Extracted("born digital\n# raw  \n"),
            ]),
            "[[page 7]] [0012] The embodiment works across columns.\n\nNext.\n\n\
             [[page 2]] born digital\n# raw\n\n"
        );
    }

    #[test]
    fn formula_pictures_stand_where_they_are_printed() {
        let at = |words: &[&str], y: f32| {
            let mut l = line(words);
            for w in &mut l.words {
                (w.x1, w.y0, w.y1) = (100.0, y, y + 10.0);
            }
            l
        };
        let picture = |y: f32, number: Option<&str>, latex: Option<&str>| {
            crate::pipeline::content::formulas::Picture {
                bbox: [0.0, y, 100.0, y + 20.0],
                number: number.map(Into::into),
                latex: latex.map(Into::into),
            }
        };
        // Between two lines of a block, and at the page's foot.
        let lines = vec![at(&["given", "by:"], 0.0), at(&["Since"], 50.0)];
        let mut page = layout(vec![block(lines, false, None)], None);
        page.pictures = vec![picture(20.0, Some("1"), None), picture(80.0, None, None)];
        let pages = [PageContent::Layout(&page)];
        assert_eq!(
            body(&pages),
            "[[page 1]] given by:\n\n[[formula (1)]]\n\nSince\n\n[[formula]]\n\n"
        );
        let note = "with nothing after it";
        assert!(render(&pages, "X.pdf", &Options::default()).contains(note));
        // Read as LaTeX: none is left unread.
        page.pictures = vec![picture(20.0, Some("1"), Some("a=b"))];
        let pages = [PageContent::Layout(&page)];
        assert!(body(&pages).contains("[[formula (1)]] a=b\n\nSince"));
        assert!(!render(&pages, "X.pdf", &Options::default()).contains(note));
    }

    #[test]
    fn cjk_lines_join_without_spaces() {
        let page = layout(
            vec![block(
                vec![line(&["国际申请"]), line(&["日为2013年"]), line(&["Next"])],
                false,
                None,
            )],
            None,
        );
        assert_eq!(
            body(&[PageContent::Layout(&page)]),
            "[[page 1]] 国际申请日为2013年 Next\n\n"
        );
    }

    #[test]
    fn column_markers_stay_inside_paragraphs() {
        let page = layout(
            vec![
                block(vec![line(&["Each", "BS."])], false, Some(13)),
                block(vec![line(&["a", "server", "310,", "a"])], false, None),
                block(
                    vec![line(&["mobile", "terminal", "may", "typ-"])],
                    true,
                    Some(14),
                ),
                block(vec![line(&["Next."])], false, None),
            ],
            None,
        );
        assert_eq!(
            body(&[PageContent::Layout(&page)]),
            "[[page 1]] [[col. 13]] Each BS.\n\na server 310, a [[col. 14]] mobile terminal may typ-\n\nNext.\n\n"
        );
        // A hyphenated word split by the column break: marker after the rejoined word.
        let page = layout(
            vec![
                block(vec![line(&["unit", "may", "typ-"])], false, None),
                block(vec![line(&["ically", "include"])], true, Some(14)),
            ],
            None,
        );
        assert_eq!(
            body(&[PageContent::Layout(&page)]),
            "[[page 1]] unit may typically [[col. 14]] include\n\n"
        );
    }

    #[test]
    fn page_markers_go_inside_paragraphs_across_pages() {
        let p1 = layout(
            vec![block(
                vec![line(&["[0012]", "unit", "may", "typ-"])],
                false,
                Some(5),
            )],
            Some("3"),
        );
        let p2 = layout(
            vec![
                block(vec![line(&["ically", "include"])], true, Some(7)),
                block(vec![line(&["[0013]", "Next."])], false, None),
            ],
            Some("4"),
        );
        let mut cover = layout(vec![], None);
        cover.page_label = Some(PageNumber::Cover(2));
        assert_eq!(
            body(&[
                PageContent::Layout(&cover),
                PageContent::Layout(&p1),
                PageContent::Layout(&p2),
            ]),
            "[[cover page 2]]\n\n[[page 3]] [[col. 5]] [0012] unit may typically \
             [[page 4]] [[col. 7]] include\n\n[0013] Next.\n\n"
        );
    }

    #[test]
    fn cjk_words_split_by_a_page_break_stay_whole() {
        let p1 = layout(
            vec![block(vec![line(&["포함할", "수", "있"])], false, None)],
            None,
        );
        let p2 = layout(
            vec![block(vec![line(&["다.", "도", "1에"])], true, None)],
            None,
        );
        let p3 = layout(
            vec![block(vec![line(&["摸传感器上的输入、"])], true, None)],
            None,
        );
        let p4 = layout(vec![block(vec![line(&["前記は"])], true, None)], None);
        let mut p1b = layout(
            vec![block(vec![line(&["检测对所述触"])], false, None)],
            None,
        );
        p1b.page_label = Some(PageNumber::Printed("3".into()));
        assert_eq!(
            body(&[PageContent::Layout(&p1), PageContent::Layout(&p2)]),
            "[[page 1]] 포함할 수 있다. [[page 2]] 도 1에\n\n"
        );
        // A marker after the split word; after clause punctuation, at the line start.
        assert_eq!(
            body(&[
                PageContent::Layout(&p1b),
                PageContent::Layout(&p3),
                PageContent::Layout(&p4)
            ]),
            "[[page 3]] 检测对所述触摸传感器上的输入、 [[page 2]] [[page 3]] 前記は\n\n"
        );
    }

    #[test]
    fn claims_are_tagged_after_page_markers() {
        let p1 = layout(
            vec![
                block(vec![line(&["CLAIMS"])], false, None),
                block(vec![line(&["1.", "A", "keyboard."])], false, None),
            ],
            Some("3"),
        );
        let p2 = layout(
            vec![block(
                vec![line(&["2.", "The", "keyboard", "of", "claim", "1."])],
                false,
                None,
            )],
            Some("4"),
        );
        assert_eq!(
            body(&[PageContent::Layout(&p1), PageContent::Layout(&p2)]),
            "[[page 3]] CLAIMS\n\n[[claim tree]] 1 ← 2\n\n[[claim 1]] 1. A keyboard.\n\n[[page 4]] [[claim 2]] 2. The keyboard of claim 1.\n\n"
        );
    }

    #[test]
    fn a_listing_runs_on_over_the_page_break() {
        let page = |lines: &[&[&str]], label: &str| {
            let lines = lines.iter().map(|l| line(l)).collect();
            layout(vec![block(lines, false, None)], Some(label))
        };
        let open = page(
            &[&["{"], &["\"name\":", "\"teapot\","], &["\"nodes\":", "["]],
            "14",
        );
        let rest = page(
            &[
                &["\"id\":", "0,"],
                &["\"mesh\":", "1"],
                &["]"],
                &["}"],
                &["Table", "3"],
            ],
            "15",
        );
        let out = body(&[PageContent::Layout(&open), PageContent::Layout(&rest)]);
        assert_eq!(out.matches("[[code]]").count(), 1, "{out}");
        assert!(out.contains("\"nodes\": [\n\"id\": 0,"), "{out}");
        assert!(out.contains("[[page 15]] Table 3"), "{out}");
        // A listing that closed at the margin stays apart from the next page's.
        let closed = page(&[&["{"], &["\"name\":", "\"teapot\""], &["}"]], "14");
        let out = body(&[PageContent::Layout(&closed), PageContent::Layout(&rest)]);
        assert_eq!(out.matches("[[code]]").count(), 2, "{out}");
    }

    #[test]
    fn literal_markers_are_broken_up() {
        let page = layout(
            vec![block(
                vec![line(&["see", "[[page", "5]]", "and", "[[2-amino]ethyl]"])],
                false,
                None,
            )],
            None,
        );
        assert_eq!(
            body(&[PageContent::Layout(&page)]),
            "[[page 1]] see [ [page 5]] and [[2-amino]ethyl]\n\n"
        );
    }
}
