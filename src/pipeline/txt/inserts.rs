//! What on a page is not running text: headings, tables, chemical structures, program code,
//! display formulas and formula pictures, and where in its blocks they stand.

use super::wording::Wording;
use super::{Marker, Options, sanitize};
use crate::pipeline::content::{chem, code, formulas, latex, sections, tables};
use crate::pipeline::kind::Kind;
use crate::pipeline::layout::PageLayout;
use crate::pipeline::ocr::Line;
use std::collections::{BTreeMap, HashMap};

/// A line of a page: its block, and its index in the block.
type At = (usize, usize);

/// Something other than running text in a block: its lines `first..=last`.
#[derive(Debug)]
pub(super) struct Insert {
    pub first: usize,
    pub last: usize,
    pub what: What,
}

/// What it is; the numbers are indices into the page's (`Inserts`).
#[derive(Debug, Clone)]
pub(super) enum What {
    Heading(sections::Kind),
    Table(usize),
    Structure(usize),
    Code(usize),
    Formula(usize),
    /// A structure without a line of its own, before line `first`: it takes no line.
    LoneStructure(usize),
    /// A formula picture before line `first`: it takes no line.
    Picture(usize),
}

impl What {
    /// Whether it takes no line of the block.
    pub fn takes_none(&self) -> bool {
        matches!(self, What::LoneStructure(_) | What::Picture(_))
    }
}

/// A page's tables, structures, code and formulas.
pub(super) struct Inserts<'a> {
    layout: &'a PageLayout,
    pub blocks: Vec<&'a [Line]>,
    /// The page's body text size (born-digital; 0 for OCR'd pages): the median.
    pub body_size: f32,
    /// The tables to write: not those that are mostly syntax code, which stay code blocks.
    pub tables: Vec<tables::Table>,
    structures: Structures,
    /// The code region each line belongs to.
    code: Vec<Vec<Option<usize>>>,
    /// Each code line's text, indented over its whole region.
    code_text: HashMap<At, String>,
    formulas: formulas::Regions,
    /// Each formula region's LaTeX, when read (`--latex`; empty without).
    latex: Vec<Option<String>>,
    /// Formula pictures (PLAN 53) by the line they are written before.
    pictures: HashMap<At, Vec<usize>>,
    /// Headings are marked in NPL only (in patents they are plain text).
    npl: bool,
    office: bool,
}

impl<'a> Inserts<'a> {
    /// `mono_code`: monospace marks code in this document. `first_page`: the document's.
    pub fn of(
        layout: &'a PageLayout,
        opts: &Options,
        wording: &Wording,
        mono_code: bool,
        first_page: bool,
    ) -> Self {
        let (npl, office) = (opts.kind.npl(), opts.kind == Kind::Office);
        let blocks: Vec<&[Line]> = layout.body.iter().map(|b| &b.lines[..]).collect();
        let formulas = formulas::regions(&blocks);
        let latex = if layout.formulas.is_empty() {
            Vec::new()
        } else {
            latex::boxes(&blocks, &formulas)
                .iter()
                .map(|b| latex::lookup(&layout.formulas, b).map(str::to_string))
                .collect()
        };
        // None in an office or party document: a search opinion quotes the prior art
        // in Courier, which is no program code (owner), and an OCR'd letterhead's
        // `Paten,%{` no syntax.
        let code = code::regions(&blocks, npl && !office, mono_code && !office, !office);
        let tables = layout
            .tables
            .iter()
            .filter(|t| !mostly_code(t, &blocks, &code))
            .map(|t| wording.table(t))
            .collect();
        Inserts {
            body_size: body_size(&blocks),
            tables,
            structures: Structures::of(layout, first_page),
            code_text: code_text(&blocks, &code),
            code,
            formulas,
            latex,
            pictures: pictures(layout),
            layout,
            blocks,
            npl,
            office,
        }
    }

    /// The inserts of block `bi` in the order they are written; `lines`: the block's, without
    /// a footnote at its end.
    pub fn in_block(&self, bi: usize, lines: &[Line]) -> Vec<Insert> {
        let headings = if self.npl {
            sections::headings(lines, self.body_size)
        } else {
            Vec::new()
        };
        let mut found: Vec<Insert> = headings
            .iter()
            .map(|(first, last, k)| Insert {
                first: *first,
                last: *last,
                what: What::Heading(k.clone()),
            })
            .collect();
        // What is found next takes its lines from what was found before.
        let take = |found: &mut Vec<Insert>, first: usize, last: usize, what: What| {
            found.retain(|f| f.last < first || f.first > last);
            found.push(Insert { first, last, what });
        };
        // Tables first, then code: their lines are neither headings nor formulas.
        let table = |l: usize| self.tables.iter().position(|t| tables::holds(t, &lines[l]));
        let mut l = 0;
        while l < lines.len() {
            let first = l;
            if let Some(t) = table(l) {
                while l + 1 < lines.len() && tables::holds(&self.tables[t], &lines[l + 1]) {
                    l += 1;
                }
                take(&mut found, first, l, What::Table(t));
            }
            l += 1;
        }
        let in_table = |a: usize, z: usize| (a..=z).any(|l| table(l).is_some());
        // Structures next: their lines are no code, formula or heading.
        let structure = |l: usize| self.structures.held.get(&(bi, l)).copied();
        for (first, last, k) in runs(lines.len(), structure) {
            if !in_table(first, last) {
                take(&mut found, first, last, What::Structure(k));
            }
        }
        for l in 0..lines.len() {
            for &k in self.structures.lone.get(&(bi, l)).into_iter().flatten() {
                found.push(Insert {
                    first: l,
                    last: l,
                    what: What::LoneStructure(k),
                });
            }
        }
        let in_structure = |a: usize, z: usize| (a..=z).any(|l| structure(l).is_some());
        let code = |l: usize| self.code[bi][l];
        for (first, last, r) in runs(lines.len(), code) {
            if !in_table(first, last) && !in_structure(first, last) {
                take(&mut found, first, last, What::Code(r));
            }
        }
        // Formula lines: runs of the page's formula regions in this block. A formula
        // overlapping a heading is not one. Not in office and party documents: a form's or
        // receipt's `=` lines (`CN=Akemi Yamazaki 12413`) passed for formulas (owner).
        let in_code = |a: usize, z: usize| (a..=z).any(|l| code(l).is_some());
        for (first, last, r) in runs(lines.len(), |l| self.formulas.region[bi][l]) {
            if !headings.iter().any(|(a, z, _)| first <= *z && *a <= last)
                && !in_code(first, last)
                && !in_table(first, last)
                && !in_structure(first, last)
                && !self.office
            {
                found.push(Insert {
                    first,
                    last,
                    what: What::Formula(r),
                });
            }
        }
        // Formula pictures, after the rest (one after the block's last line stands at its end).
        for l in 0..=self.blocks[bi].len() {
            for &k in self.pictures.get(&(bi, l)).into_iter().flatten() {
                let l = l.min(lines.len());
                found.push(Insert {
                    first: l,
                    last: l,
                    what: What::Picture(k),
                });
            }
        }
        // What takes no line comes first among those at its line.
        found.sort_by_key(|f| (f.first, !f.what.takes_none()));
        found
    }

    /// The marker of a formula region.
    pub fn formula(&self, r: usize) -> Marker {
        Marker::Formula(
            self.formulas.numbers[r].clone(),
            self.latex.get(r).cloned().flatten(),
        )
    }

    /// The marker of a formula picture.
    pub fn picture(&self, k: usize) -> Marker {
        let p = &self.layout.pictures[k];
        Marker::Formula(p.number.clone(), p.latex.clone())
    }

    /// A structure's printed label and its SMILES.
    pub fn structure(&self, k: usize) -> (Option<String>, Option<String>) {
        (
            self.structures.labels[k].clone(),
            self.layout.structures[k].smiles.clone(),
        )
    }

    /// The code in lines `first..=last` of block `bi`.
    pub fn code_text(&self, bi: usize, first: usize, last: usize) -> String {
        (first..=last)
            .map(|l| self.code_text[&(bi, l)].as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The runs of lines `0..n` that belong to the same thing: first line, last line, the thing.
fn runs(n: usize, of: impl Fn(usize) -> Option<usize>) -> Vec<(usize, usize, usize)> {
    let mut out: Vec<(usize, usize, usize)> = Vec::new();
    for l in 0..n {
        let Some(r) = of(l) else { continue };
        match out.last_mut() {
            Some((_, last, k)) if *last + 1 == l && *k == r => *last = l,
            _ => out.push((l, l, r)),
        }
    }
    out
}

fn body_size(blocks: &[&[Line]]) -> f32 {
    let mut sizes: Vec<f32> = blocks
        .iter()
        .flat_map(|b| b.iter().flat_map(|l| &l.words))
        .map(|w| w.style.size)
        .filter(|&s| s > 0.0)
        .collect();
    sizes.sort_by(f32::total_cmp);
    sizes.get(sizes.len() / 2).copied().unwrap_or(0.0)
}

fn mostly_code(t: &tables::Table, blocks: &[&[Line]], code: &[Vec<Option<usize>>]) -> bool {
    let (mut inside, mut in_code) = (0, 0);
    for (lines, code) in blocks.iter().zip(code) {
        for (l, r) in lines.iter().zip(code) {
            if tables::holds(t, l) {
                inside += 1;
                in_code += usize::from(r.is_some());
            }
        }
    }
    2 * in_code > inside
}

fn code_text(blocks: &[&[Line]], code: &[Vec<Option<usize>>]) -> HashMap<At, String> {
    let mut regions: BTreeMap<usize, Vec<At>> = BTreeMap::new();
    for (b, lines) in code.iter().enumerate() {
        for (l, r) in lines.iter().enumerate() {
            if let Some(r) = r {
                regions.entry(*r).or_default().push((b, l));
            }
        }
    }
    let mut out = HashMap::new();
    for at in regions.values() {
        let lines: Vec<&Line> = at.iter().map(|&(b, l)| &blocks[b][l]).collect();
        for (k, t) in at.iter().zip(code::text(&lines)) {
            out.insert(*k, sanitize(&t));
        }
    }
    out
}

/// The chemical structures of a page in its text: each is written once, as a marker.
struct Structures {
    /// Lines that are a structure's: atom labels, bonds read as letters, its label.
    held: HashMap<At, usize>,
    labels: Vec<Option<String>>,
    /// Structures without a line of their own, by the first line below their top in their
    /// column (reading order).
    lone: HashMap<At, Vec<usize>>,
}

impl Structures {
    fn of(layout: &PageLayout, first_page: bool) -> Structures {
        let s = &layout.structures;
        let mut held: HashMap<At, usize> = HashMap::new();
        let mut labels: Vec<Option<String>> = vec![None; s.len()];
        for (bi, b) in layout.body.iter().enumerate() {
            for (li, l) in b.lines.iter().enumerate() {
                if let Some(k) = s.iter().position(|s| chem::holds(s, l)) {
                    held.insert((bi, li), k);
                    // A label under a structure is its own (two compounds' labels
                    // read as one line); else the line's last word, as a label.
                    for w in &l.words {
                        if let (Some(j), Some(t)) = (chem::under(s, w), chem::label(&w.text)) {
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
        let mut lone: HashMap<At, Vec<usize>> = HashMap::new();
        for (k, s) in s.iter().enumerate() {
            // Not on a document's first page: its office logo and its abstract's drawing
            // pass for structures there (FR 3 143 390 A1, HK 40068085 A's network).
            if first_page || held.values().any(|&j| j == k) {
                continue;
            }
            let at = layout.body.iter().enumerate().find_map(|(bi, b)| {
                let li = b.lines.iter().position(|l| chem::before(s, l))?;
                Some((bi, li))
            });
            if let Some(at) = at {
                lone.entry(at).or_default().push(k);
            }
        }
        Structures { held, labels, lone }
    }
}

/// Formula pictures by their place: before the nearest line below the picture over its
/// columns; none below (the page's foot): after the lowest line above it.
fn pictures(layout: &PageLayout) -> HashMap<At, Vec<usize>> {
    let mut out: HashMap<At, Vec<usize>> = HashMap::new();
    for (k, p) in layout.pictures.iter().enumerate() {
        let over = |l: &Line| l.words.iter().any(|w| w.x0 < p.bbox[2] && w.x1 > p.bbox[0]);
        let blocks = || layout.body.iter().enumerate();
        let below = blocks()
            .flat_map(|(bi, b)| b.lines.iter().enumerate().map(move |(li, l)| (bi, li, l)))
            .filter_map(|(bi, li, l)| {
                let y0 = l.words.first()?.y0;
                (y0 >= p.bbox[3] - 2.0 && over(l)).then_some((y0, (bi, li)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let above = || {
            blocks()
                .filter_map(|(bi, b)| {
                    let last = b.lines.last()?;
                    let y1 = last.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
                    (y1 <= p.bbox[1] + 2.0 && b.lines.iter().any(over))
                        .then_some((y1, (bi, b.lines.len())))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0))
        };
        if let Some((_, at)) = below.or_else(above) {
            out.entry(at).or_default().push(k);
        }
    }
    out
}
