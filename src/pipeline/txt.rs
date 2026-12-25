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

use crate::eval::dehyphenate_keeping;
use crate::pipeline::kind::Kind;
use crate::pipeline::layout::{PageLayout, digital::cjk, pages::PageNumber};
use crate::pipeline::repair::fixups;
use crate::pipeline::{
    content::chem,
    content::code,
    content::communications,
    content::footnotes,
    content::formulas,
    content::sections,
    content::tables,
    patent::{claims, embodiments},
};
use crate::version::VERSION;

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

/// The first line of the `.txt` and Markdown files: what the file is and how to read the
/// markers it uses, and only those (a paper gets no claim notes, a patent no reference
/// notes), as an HTML comment (hidden when Markdown is rendered). `source` is the PDF's
/// file name.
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

pub fn declaration(source: &str, paragraphs: &[Paragraph], markdown: bool) -> String {
    let used = |f: fn(&Marker) -> bool| paragraphs.iter().any(|p| p.markers.iter().any(f));
    let mut out = format!(
        "<!-- {} as text, by okra {VERSION}.",
        source.replace("-->", "->")
    );
    let mut say = |s: &str| {
        out.push(' ');
        out.push_str(s);
    };
    if used(|m| matches!(m, Marker::Page(_))) {
        say("[[page N]] marks where printed page N begins");
    }
    if used(|m| matches!(m, Marker::Page(p) if p.starts_with("cover"))) {
        say(
            "([[cover page N]]: unnumbered front pages; the PDF page number where none is printed)",
        );
    }
    if used(|m| matches!(m, Marker::Column(_))) {
        say("and [[col. N]] where printed column N begins");
    }
    if used(|m| matches!(m, Marker::Page(_))) {
        say("; paragraphs and hyphenated words run on across them.");
    }
    if used(|m| matches!(m, Marker::Page(p) if p.starts_with("drawing"))) {
        say(
            "[[drawing sheet N/M]] is a drawing sheet: its figures ([[FIG. N]]), its reference \
             signs with the terms the description gives them, and its other words.",
        );
    }
    if used(|m| matches!(m, Marker::Claim(_))) {
        say("[[claim N]] marks where claim N begins.");
    }
    if used(|m| matches!(m, Marker::Inid(_))) {
        say(
            "[[INID NN]] marks a bibliographic field of the front page by its INID code (WIPO \
             ST.9: 21 application number, 22 filing date, 72 inventor …), restored from the \
             field's label where OCR garbled the printed code.",
        );
    }
    if used(|m| matches!(m, Marker::Embodiment(_))) {
        say("[[embodiment N]] marks where the description explains embodiment N in detail.");
    }
    if used(|m| matches!(m, Marker::ClaimTree)) {
        say(
            "[[claim tree]] before a claim set gives its dependencies (`1 ← 2, 3` means \
             claims 2 and 3 refer back to claim 1; a claim never right of an arrow is \
             independent; `1 ⇠ 8`: claim 8, an independent claim of another category, is \
             defined by reference to claim 1).",
        );
    }
    if used(|m| matches!(m, Marker::Section(_))) {
        say("[[section N]] marks the heading of section N, as numbered in the document.");
    }
    if used(|m| matches!(m, Marker::Abstract | Marker::Keywords)) {
        say("[[abstract]] and [[keywords]] mark the abstract and the keywords.");
    }
    if used(|m| matches!(m, Marker::Stamp)) {
        say(
            "[[epo stamp]] marks the stamp the EPO added to the document (its XP number, the download date): not part of the document.",
        );
    }
    if used(|m| matches!(m, Marker::Contents)) {
        say(
            "[[contents]] marks a table of contents: a list of headings and page numbers, not text.",
        );
    }
    if used(|m| matches!(m, Marker::References)) {
        say(
            "[[references]] marks the start of the bibliography: what follows are cited \
             works, whose words are not this document's own content.",
        );
    }
    if used(|m| matches!(m, Marker::Table)) {
        say(
            "[[table]] … [[end table]] enclose a table, as a pipe table, or as an HTML table \
             where a cell spans columns (first row: the header; a cell spanning rows appears \
             in one of them).",
        );
    }
    if used(|m| matches!(m, Marker::Code)) {
        say(
            "[[code]] … [[end code]] enclose program code (set in a monospace font), with its \
             line breaks and indentation as printed.",
        );
    }
    if used(|m| matches!(m, Marker::Sequences)) {
        say(
            "[[sequence listing]] … [[end sequence listing]] enclose a page of a sequence \
             listing (WIPO ST.25), a row a line as printed: its nucleotides read again in \
             their alphabet and its amino-acid codes set right where OCR misread a letter.",
        );
    }
    if used(|m| matches!(m, Marker::Footnote)) {
        say(
            "[[footnote]] marks a footnote, moved out of the text it interrupted to after \
             that paragraph.",
        );
    }
    if used(|m| matches!(m, Marker::Formula(..))) {
        say(
            "[[formula (N)]] marks a display formula (numbered N if printed): its line(s) are \
             as read, so symbols, sub- and superscripts, fractions and roots may be missing or \
             wrong; check the PDF.",
        );
    }
    if used(|m| matches!(m, Marker::Formula(_, Some(_)))) {
        say(
            "[[formula (N)]] followed by LaTeX on its line: a formula set apart on a scanned \
             page or drawn as a picture, read by the formula model in place of its OCR'd \
             lines; check it against the PDF.",
        );
    }
    // A formula picture that wasn't read (PLAN 53): its marker alone.
    let unread = |p: &Paragraph| {
        matches!(p.markers.last(), Some(Marker::Formula(_, None)))
            && p.text.chars().all(|c| c == MARK || c == ' ')
    };
    if paragraphs.iter().any(unread) {
        say(
            "[[formula (N)]] with nothing after it: the formula is a picture in the PDF, not \
             read; see the PDF.",
        );
    }
    if used(|m| matches!(m, Marker::Structure(..))) {
        say(
            "[[chemical structure (I)]] marks a chemical structure drawn on the page, with its \
             label if printed beside it or named by the sentence before it, in place of the \
             letters OCR makes of its atoms and bonds; see the PDF.",
        );
    }
    if used(|m| matches!(m, Marker::Structure(_, Some(_)))) {
        say(
            "A SMILES after the marker is the structure as a model (MolScribe) read the \
             drawing, stereocentres and double bonds as it read them, a variable group (R, X, \
             Ar) as *, named after \
             the SMILES as CXSMILES atom labels (`|$;_R1;;X$|`: _R1 the R group R1); check it \
             against the PDF.",
        );
    }
    if markdown {
        say("The markers are in backticks.");
    }
    out.replace(" ;", ";") + " -->"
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

/// The document's paragraphs in reading order, with continued blocks (over a column or
/// page break) joined to the paragraph they continue and hyphens at line ends rejoined.
/// Each page and column marker goes where its page or column starts: at the start of a
/// paragraph, inside a joined one, or after a word that the break splits (`place`). A page without text gets a paragraph of just its marker.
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

/// A chart's figure, when the detector titled it with one (`title: FIG. 11`: one chart per
/// figure on a sheet of several), and the chart without that title. The figure is written
/// outside the chart, as its tag (owner: the figure number belongs to the outer level; a
/// chart's title is its own reference number).
fn figure_of_chart(m: &str) -> (Option<&str>, &str) {
    let parsed = m.strip_prefix("---\ntitle: ").and_then(|r| {
        let (title, rest) = r.split_once('\n')?;
        let body = rest.strip_prefix("---\n")?;
        title.starts_with("FIG. ").then_some((title, body))
    });
    match parsed {
        Some((title, body)) => (Some(title), body),
        None => (None, m),
    }
}

/// A chart as written: its figure tag first, if it has one, then the mermaid block.
fn chart_paragraphs(figure: Option<&str>, chart: String) -> Vec<Paragraph> {
    let mut out = Vec::new();
    if let Some(f) = figure {
        out.push(Paragraph {
            text: format!("[[{f}]]"),
            markers: Vec::new(),
            raw: false,
            office: false,
        });
    }
    out.push(Paragraph {
        text: format!("```mermaid\n{chart}```"),
        markers: Vec::new(),
        raw: true,
        office: false,
    });
    out
}

/// What the writer does to a chart the detector found, from the document's description:
/// box words repaired (`repair::vocabulary`), box numbers checked against the numbers the
/// description cites and arrows oriented by them (`repair::step_numbers`); sheets of
/// mirrored or garbled text read as boxes are no charts (`vocabulary::legible`).
pub struct ChartRepair {
    vocab: crate::pipeline::repair::vocabulary::Vocabulary,
    cites: crate::pipeline::repair::step_numbers::Citations,
}

impl ChartRepair {
    pub fn new(description: &[String]) -> Self {
        ChartRepair {
            vocab: crate::pipeline::repair::vocabulary::counts(
                description.iter().map(String::as_str),
            ),
            cites: crate::pipeline::repair::step_numbers::citations(&description.join(" ")),
        }
    }

    /// The chart as written, or `None` for a sheet of garbled text.
    pub fn finish(&self, chart: &str, figure: Option<&str>) -> Option<String> {
        if !crate::pipeline::repair::vocabulary::legible(chart, &self.vocab) {
            return None;
        }
        let m = crate::pipeline::repair::vocabulary::fix_chart(chart, &self.vocab).0;
        Some(crate::pipeline::repair::step_numbers::orient(
            &crate::pipeline::repair::step_numbers::fix_chart(&m, &self.cites, figure).0,
        ))
    }
}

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

/// An office communication's sections (PLAN 25, `communications`): a heading run into its
/// section and the next one split into paragraphs of their own, a section number that lost
/// its dot read again from its neighbours. `all`: the whole document is an office document;
/// otherwise only the paragraphs of its office pages.
fn communication_sections(paragraphs: &mut Vec<Paragraph>, all: bool) {
    let eligible = |p: &Paragraph| !p.raw && (all || p.office);
    // Leading markers (a page marker) and spaces: their length in bytes.
    let lead = |t: &str| {
        t.len()
            - t.trim_start_matches(|c: char| c == MARK || c.is_whitespace())
                .len()
    };
    let mut i = 0;
    while i < paragraphs.len() {
        let cuts = if eligible(&paragraphs[i]) {
            communications::run_in(&paragraphs[i].text, lead(&paragraphs[i].text))
        } else {
            Vec::new()
        };
        if cuts.is_empty() {
            i += 1;
            continue;
        }
        let p = paragraphs.remove(i);
        let mut markers = p.markers.into_iter();
        let mut from = 0;
        let ends: Vec<usize> = cuts.iter().copied().chain([p.text.len()]).collect();
        for (k, end) in ends.into_iter().enumerate() {
            let piece = &p.text[from..end];
            let n = piece.matches(MARK).count();
            paragraphs.insert(
                i + k,
                Paragraph {
                    text: piece.trim_end().to_string(),
                    markers: markers.by_ref().take(n).collect(),
                    raw: false,
                    office: p.office,
                },
            );
            from = end;
        }
        i += cuts.len() + 1;
    }
    // The section numbers paragraphs start with, in order.
    let starts: Vec<(usize, usize, String)> = paragraphs
        .iter()
        .enumerate()
        .filter(|(_, p)| eligible(p))
        .filter_map(|(i, p)| {
            let at = lead(&p.text);
            let mut words = p.text[at..].split_whitespace();
            let first = words.next()?;
            (communications::numeric(first) && words.next().is_some())
                .then(|| (i, at, first.to_string()))
        })
        .collect();
    let mut prev: Option<Vec<u32>> = None;
    for j in 0..starts.len() {
        let (i, at, token) = &starts[j];
        let next = starts
            .get(j + 1)
            .and_then(|(_, _, t)| communications::number(t));
        let fixed = match (&prev, &next) {
            (Some(prev), Some(next)) => communications::renumber(prev, token, next),
            _ => None,
        };
        if let Some(f) = &fixed {
            let p = &mut paragraphs[*i];
            p.text.replace_range(*at..*at + token.len(), f);
        }
        let read = fixed.as_deref().unwrap_or(token);
        if let Some(n) = communications::number(read) {
            prev = Some(n);
        }
    }
}

/// An embodiment's headline OCR ran into the end of the paragraph before (`… can be reduced.
/// Embodiment 3.`, EP 1 725 046 B1) made a paragraph of its own.
fn split_trailing_headlines(paragraphs: &mut Vec<Paragraph>) {
    let mut i = 0;
    while i < paragraphs.len() {
        if !paragraphs[i].raw
            && let Some(at) = embodiments::trailing_headline(&paragraphs[i].text)
        {
            let p = &mut paragraphs[i];
            let rest = p.text[at..].to_string();
            let kept = p.text[..at].matches(MARK).count();
            let moved = p.markers.split_off(kept.min(p.markers.len()));
            p.text = p.text[..at].trim_end().to_string();
            paragraphs.insert(
                i + 1,
                Paragraph {
                    text: rest,
                    markers: moved,
                    raw: false,
                    office: false,
                },
            );
            i += 1;
        }
        i += 1;
    }
}

/// `[[embodiment N]]` where the description explains embodiment N in detail (owner): in the
/// detailed description (from its heading, `DESCRIPTION OF EMBODIMENTS`, `具体实施方式`…, else
/// after the list of drawings) up to the claims, at embodiment N's headline if it has one
/// (Japanese publications head each embodiment: owner), else at its first explicit mention
/// (`Embodiment 1`, `第2実施形態`), numbered 1, 2, 3 … in order; at least two, or none (a lone
/// `embodiment 1` elsewhere is no numbering).
fn tag_embodiments(paragraphs: &mut [Paragraph]) {
    let visible: Vec<String> = paragraphs
        .iter()
        .map(|p| {
            if p.raw {
                String::new()
            } else {
                visible_text(&p.text).trim().to_string()
            }
        })
        .collect();
    let claims = paragraphs
        .iter()
        .position(|p| {
            p.markers
                .iter()
                .any(|m| matches!(m, Marker::Claim(_) | Marker::ClaimTree))
        })
        .unwrap_or(paragraphs.len());
    let figure_item = |t: &str| {
        let t = t
            .split_once(' ')
            .filter(|(first, _)| crate::pipeline::patent::numbering::label(first).is_some())
            .map_or(t, |(_, rest)| rest)
            .trim_start_matches(['[', '【']);
        ["FIG", "Fig", "図", "图", "圖", "도 ", "도"]
            .iter()
            .any(|f| t.starts_with(f))
    };
    let start = match visible[..claims]
        .iter()
        .position(|t| embodiments::detailed_heading(t))
    {
        Some(h) => h + 1,
        // No heading: after the last item of the list of drawings, if there is one.
        None => {
            let first = visible[..claims].iter().position(|t| figure_item(t));
            match first {
                Some(f) => {
                    f + visible[f..claims]
                        .iter()
                        .take_while(|t| figure_item(t))
                        .count()
                }
                None => 0,
            }
        }
    };
    let mut found: Vec<(usize, u32)> = Vec::new();
    let mut from = start;
    for n in 1.. {
        let range = from..claims;
        let head = range
            .clone()
            .find(|&i| embodiments::headline(&visible[i]) == Some(n));
        let first = range
            .clone()
            .find(|&i| embodiments::mentions(&visible[i]).contains(&n));
        let Some(at) = head.or(first) else { break };
        found.push((at, n));
        from = at + 1;
    }
    if found.len() < 2 {
        return;
    }
    for (at, n) in found {
        let p = &mut paragraphs[at];
        // A headline whose opening bracket went to the paragraph number (`[0097] 第2実施形態]`):
        // given back (`[0097] [第2実施形態]`).
        if let Some(label) = visible_text(&p.text)
            .split_whitespace()
            .next()
            .map(str::to_string)
            && crate::pipeline::patent::numbering::label(&label).is_some()
            && let Some(at_label) = p.text.find(&label)
        {
            let after = at_label + label.len();
            let rest = p.text[after..].trim_start();
            if let Some(close) = rest.find([']', '】', '）', ')'])
                && close <= 40
                && !rest[..close].contains(['[', '【', '（', '('])
                && embodiments::mentions(&rest[..close]) == [n]
            {
                let open = match rest[close..].chars().next() {
                    Some('】') => '【',
                    Some('）') => '（',
                    Some(')') => '(',
                    _ => '[',
                };
                let at_rest = p.text.len() - rest.len();
                p.text.insert(at_rest, open);
            }
        }
        let rest = p.text.trim_start_matches([MARK, ' ']).to_string();
        let lead = p.text.len() - rest.len();
        let lead = p.text[..lead].chars().filter(|&c| c == MARK).count();
        p.text = format!("{} {rest}", marks(lead + 1));
        p.markers.insert(lead, Marker::Embodiment(n));
    }
}

/// Paragraph numbers that lost their brackets at a paragraph's start (`0096`, `[0102`:
/// most labels of the Japanese WO pamphlet of EP 17830981) written with them again, in the
/// document's style, when the document numbers its paragraphs so: at least two intact labels
/// of that width, or at least five such starts in increasing order.
fn restore_label_brackets(paragraphs: &mut [Paragraph]) {
    use crate::pipeline::patent::numbering::{bare_label, label};
    let first = |p: &Paragraph| {
        visible_text(&p.text)
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_string()
    };
    let intact: Vec<(String, usize)> = paragraphs
        .iter()
        .filter(|p| !p.raw)
        .filter_map(|p| {
            let t = first(p);
            label(&t).map(|(_, w)| (t, w))
        })
        .collect();
    let bare: Vec<(usize, u32, usize)> = paragraphs
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.raw)
        .filter_map(|(i, p)| bare_label(&first(p)).map(|(n, w)| (i, n, w)))
        .collect();
    for width in [4, 5] {
        let style = intact
            .iter()
            .find(|(_, w)| *w == width)
            .map(|(t, _)| t.clone());
        let ours: Vec<&(usize, u32, usize)> = bare.iter().filter(|b| b.2 == width).collect();
        let increasing = ours.windows(2).filter(|w| w[1].1 > w[0].1).count();
        let enough = intact.iter().filter(|(_, w)| *w == width).count() >= 2
            || (ours.len() >= 5 && increasing + 1 >= ours.len() * 4 / 5);
        if !enough {
            continue;
        }
        let (open, close) = match style.as_deref().and_then(|s| s.chars().next()) {
            Some('【') => ("【", "】"),
            Some('(') => ("(", ")"),
            _ => ("[", "]"),
        };
        for &&(i, n, w) in &ours {
            let p = &mut paragraphs[i];
            let token = first(p);
            if let Some(at) = p.text.find(&token) {
                p.text
                    .replace_range(at..at + token.len(), &format!("{open}{n:0w$}{close}"));
            }
        }
    }
}

/// A paragraph number missing between its neighbours looked for between them as OCR may
/// have misread its brackets (`.0177]` for `[0177]`, `numbering::damaged_label`): where it
/// follows the end of a sentence, the paragraph is split there and the label written as its
/// neighbours are; at a paragraph's start the label is repaired (owner: double-check gaps in
/// the numbering; KR 10-1444091 B1 ran paragraph 0177 into 0176). Four- or five-digit labels
/// only.
fn split_damaged_labels(paragraphs: &mut Vec<Paragraph>) {
    use crate::pipeline::patent::numbering::{damaged_label, label};
    let visible = |p: &Paragraph| visible_text(&p.text).trim().to_string();
    // The last numbered paragraph: (index, number, width, its label token).
    let mut last: Option<(usize, u32, usize, String)> = None;
    let mut i = 0;
    while i < paragraphs.len() {
        let v = visible(&paragraphs[i]);
        let Some((m, width)) = (!paragraphs[i].raw).then(|| label(&v)).flatten() else {
            i += 1;
            continue;
        };
        let token = v.split_whitespace().next().unwrap_or_default().to_string();
        if let Some((from, n, w, ref neighbour)) = last
            && w == width
            && width >= 4
            && m > n + 1
            && let Some((at, start)) = (from..i).find_map(|j| {
                find_damaged(&paragraphs[j].text, n + 1, width, damaged_label).map(|s| (j, s))
            })
        {
            let digits = format!("{:0width$}", n + 1);
            let open: String = neighbour
                .chars()
                .take_while(|c| !c.is_ascii_digit())
                .collect();
            let close: String = neighbour
                .chars()
                .skip_while(|c| !c.is_ascii_digit())
                .skip_while(|c| c.is_ascii_digit())
                .collect();
            let fixed = format!("{open}{digits}{close}");
            let p = &paragraphs[at];
            let end = start
                + p.text[start..]
                    .find(char::is_whitespace)
                    .unwrap_or(p.text.len() - start);
            i = split_paragraph(paragraphs, at, start, end, &fixed);
            last = Some((i, n + 1, width, fixed));
            i += 1;
            continue;
        }
        last = Some((i, m, width, token));
        i += 1;
    }
}

/// Paragraph `at` split at byte `start`: its text before stays, `label` and the text from
/// `end` on become a new paragraph after it, with the markers that were there. When nothing
/// but markers comes before, the label is put in place (`start..end` replaced) instead.
/// Returns the index of the paragraph that now starts with `label`.
fn split_paragraph(
    paragraphs: &mut Vec<Paragraph>,
    at: usize,
    start: usize,
    end: usize,
    label: &str,
) -> usize {
    let p = &mut paragraphs[at];
    let before = p.text[..start].trim_end().to_string();
    let rest = &p.text[end..];
    let after = if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        rest.to_string()
    } else {
        format!(" {rest}")
    };
    // Only markers before the label, or a mark of noise (`~ 11.`): the paragraph starts here.
    let visible = visible_text(&before);
    if visible.trim().chars().count() <= 2 && !visible.chars().any(char::is_alphanumeric) {
        let before: String = before.chars().filter(|&c| c == MARK).collect();
        let gap = if before.is_empty() { "" } else { " " };
        p.text = format!("{before}{gap}{label}{after}");
        return at;
    }
    let kept = before.matches(MARK).count();
    let moved = p.markers.split_off(kept.min(p.markers.len()));
    p.text = before;
    paragraphs.insert(
        at + 1,
        Paragraph {
            text: format!("{label}{after}"),
            markers: moved,
            raw: false,
            office: false,
        },
    );
    at + 1
}

/// Claims run together into the claim before (`청구항3 삭제청구항4 삭제청구항5 제1항에…`:
/// deleted claims on one line, KR 10-1444091 B1), split where a missing claim's label stands
/// inside the claims between its neighbours: `청구항N` (KR), `【請求項N】` (JP), or `N.`
/// after the end of a sentence and before a capital or CJK text (owner: double-check gaps in
/// the numbering).
fn split_run_together_claims(paragraphs: &mut Vec<Paragraph>) {
    for _ in 0..200 {
        let visible: Vec<String> = paragraphs
            .iter()
            .map(|p| {
                if p.raw {
                    String::new()
                } else {
                    visible_text(&p.text).trim_start().to_string()
                }
            })
            .collect();
        let texts: Vec<&str> = visible.iter().map(String::as_str).collect();
        let sets = claims::claim_sets(&texts);
        let found = sets.iter().find_map(|set| {
            set.windows(2).find_map(|w| {
                let ((i, n), (j, m)) = (w[0], w[1]);
                (m > n + 1)
                    .then(|| {
                        (i..j).find_map(|k| {
                            claim_label_inside(&paragraphs[k].text, n + 1).map(|r| (k, r))
                        })
                    })
                    .flatten()
            })
        });
        let Some((at, (start, end, label))) = found else {
            return;
        };
        split_paragraph(paragraphs, at, start, end, &label);
    }
}

/// Where claim `k`'s label stands inside `text` (not at its start): byte range of the label
/// and the label as written (with a space after).
fn claim_label_inside(text: &str, k: u32) -> Option<(usize, usize, String)> {
    let not_digit_after = |i: usize| !text[i..].starts_with(|c: char| c.is_ascii_digit());
    for label in [
        format!("청구항{k}"),
        format!("청구항 {k}"),
        format!("【請求項{k}】"),
        format!("[請求項{k}]"),
        format!("[权利要求{k}]"),
        format!("[Revendication {k}]"),
        format!("[Claim {k}]"),
        format!("[Anspruch {k}]"),
    ] {
        let mut from = 0;
        while let Some(i) = text[from..].find(&label).map(|i| i + from) {
            let end = i + label.len();
            // A struck-out old label glued on before it (`verre. {Revendication-9}[Revendication
            // 13]`, a marked-up claim set) goes with it, and is dropped.
            let glued = text[..i]
                .char_indices()
                .rev()
                .take_while(|(_, c)| !c.is_whitespace())
                .last()
                .map_or(i, |(j, _)| j);
            let start =
                if label.starts_with("[R") || label.starts_with("[C") || label.starts_with("[A") {
                    glued
                } else {
                    i
                };
            if start > 0 && not_digit_after(end) && !visible_text(&text[..start]).trim().is_empty()
            {
                return Some((start, end, label));
            }
            from = end;
        }
    }
    // `N.` after a sentence's end, before a capital or CJK text; also `N,` (OCR's comma for
    // the full stop: `H. 4, A compound as claimed`), after page and column markers (`… -4-ol.
    // [[page 21]] [[col. 35]] 9. The method`), or after a lone mark of noise opening the
    // paragraph (`~ 11. The mobile terminal`).
    let label = format!("{k}.");
    let comma = format!("{k},");
    let mut prev: Option<&str> = None;
    let mut noise_only = false;
    let mut skipped = 0;
    let mut offset = 0;
    let tokens: Vec<&str> = text.split_inclusive(char::is_whitespace).collect();
    for (t, token) in tokens.iter().enumerate() {
        let word = token.trim_end();
        let start = offset;
        offset += token.len();
        if (word == label || word == comma)
            && (prev.is_some_and(|p| p.ends_with(['.', ';', '。', '；']))
                || (prev.is_none() && noise_only))
            && tokens
                .get(t + 1)
                .and_then(|n| n.chars().next())
                .is_some_and(|c| {
                    c.is_uppercase()
                        || ('\u{3040}'..='\u{9FFF}').contains(&c)
                        || ('\u{AC00}'..='\u{D7AF}').contains(&c)
                })
        {
            return Some((start, start + word.len(), label.clone()));
        }
        let markers_only = word.chars().all(|c| c == MARK);
        if prev.is_none() && !word.is_empty() && !markers_only {
            // A mark of noise (`~`, `'`, `·`) before anything else.
            let mark = word.chars().count() <= 2 && !word.chars().any(char::is_alphanumeric);
            noise_only = mark
                && (t == 0
                    || noise_only
                    || tokens[..t]
                        .iter()
                        .all(|w| w.trim_end().chars().all(|c| c == MARK)));
            if mark {
                continue;
            }
        }
        // Up to three short tokens of margin noise between a sentence's end and the number
        // (`méthyle. ; C Le 7. Dérivé`, EP 0 014 057 B1 read by PaddleOCR) keep the end.
        let short = word.chars().count() <= 2 && !word.ends_with('.');
        if short && prev.is_some_and(|p| p.ends_with(['.', ';', '。', '；'])) && skipped < 3 {
            skipped += 1;
            continue;
        }
        skipped = 0;
        if !word.is_empty() && !markers_only {
            prev = Some(word);
        }
    }
    None
}

/// Byte offset in `text` of a token that is paragraph number `k` misread (`is_damaged`) or
/// bare, at the text's start (after markers) or after the end of a sentence (`.`, `:`, `;`,
/// `)`, `。` …).
fn find_damaged(
    text: &str,
    k: u32,
    width: usize,
    is_damaged: impl Fn(&str, u32, usize) -> bool,
) -> Option<usize> {
    let mut prev: Option<&str> = None;
    let mut offset = 0;
    for token in text.split_inclusive(char::is_whitespace) {
        let word = token.trim_end();
        let start = offset;
        offset += token.len();
        if word.is_empty() {
            continue;
        }
        let boundary = match prev {
            None => true,
            Some(p) => {
                p.chars().all(|c| c == MARK)
                    || p.ends_with(['.', ':', ';', ')', '。', '！', '？', '」', '）'])
            }
        };
        // The bare number too (`0098 第2実施形態では`), only where exactly it is missing.
        let bare = word == format!("{k:0width$}");
        if boundary && (is_damaged(word, k, width) || bare) {
            return Some(start);
        }
        prev = Some(word);
    }
    None
}

/// A claim or paragraph number alone as a paragraph (`1.`, `[0012]`: the label pass found it
/// but its text line went elsewhere) put in front of the next paragraph, when the next one
/// has no number of its own and the label continues the numbering: 1, or at most two past
/// the last number before it (EP 0 197 648 B1: `1.` above `Verfahren, um …`, so the German
/// claims went unrecognised, owner's review; a stray `31.` among claims 17–18 of
/// WO2005011681 stays as it is).
fn join_lone_labels(paragraphs: &mut Vec<Paragraph>) {
    let visible = |p: &Paragraph| visible_text(&p.text).trim().to_string();
    // The number of a label (`12.`, `[0012]`) or of a paragraph starting with one.
    let number = |t: &str| -> Option<(u32, bool)> {
        let (digits, alone) = if let Some(r) = t.strip_prefix('[') {
            let end = r.find(']')?;
            (&r[..end], end + 2 == t.len())
        } else {
            let end = t.find(|c: char| !c.is_ascii_digit())?;
            if !t[end..].starts_with('.') {
                return None;
            }
            (&t[..end], end + 1 == t.len())
        };
        let n =
            (!digits.is_empty() && digits.len() <= 5 && digits.bytes().all(|b| b.is_ascii_digit()))
                .then(|| digits.parse().ok())??;
        Some((n, alone))
    };
    let mut last: Option<u32> = None;
    let mut i = 0;
    while i + 1 < paragraphs.len() {
        let (a, b) = (visible(&paragraphs[i]), visible(&paragraphs[i + 1]));
        let label = number(&a);
        // A heading after a bracketed number is no text of it: the number stands above a
        // formula or table image (EP 1 725 046 B1: `[0265]`, image, `1-3) Isotropic
        // Transformation (required number of motion vectors: 2)`).
        let heading = a.starts_with('[')
            && b.split_whitespace().count() <= 12
            && !b.trim_end().ends_with(['.', ':', ';', '。', '：']);
        if let Some((n, true)) = label
            && !heading
            && !paragraphs[i].raw
            && !paragraphs[i + 1].raw
            && !b.is_empty()
            && number(&b).is_none()
            && (n == 1 || last.is_some_and(|l| l < n && n <= l + 2))
        {
            let first = paragraphs.remove(i);
            let next = &mut paragraphs[i];
            next.text = format!("{} {}", first.text.trim_end(), next.text.trim_start());
            let mut markers = first.markers;
            markers.append(&mut next.markers);
            next.markers = markers;
            last = Some(n);
            i += 1;
            continue;
        }
        if let Some((n, _)) = label {
            last = Some(n);
        }
        i += 1;
    }
}

/// Marks paragraphs that start with a run-in label (`Abstract—…`, `Keywords: …`,
/// `References 1. …`; `sections::run_in`), after the markers already there.
fn tag_run_in(paragraphs: &mut [Paragraph]) {
    for p in paragraphs.iter_mut().filter(|p| !p.raw) {
        let tagged = p
            .markers
            .iter()
            .any(|m| matches!(m, Marker::Abstract | Marker::Keywords | Marker::References));
        let rest = p.text.trim_start_matches([MARK, ' ']);
        let marker = if sections::epo_stamp(rest) {
            Marker::Stamp
        } else if let Some(kind) = sections::run_in(rest).filter(|_| !tagged) {
            Marker::from(kind)
        } else {
            continue;
        };
        let lead = p.text[..p.text.len() - rest.len()]
            .chars()
            .filter(|&c| c == MARK)
            .count();
        p.text = format!("{} {rest}", marks(lead + 1));
        p.markers.insert(lead, marker);
    }
}

/// Puts an `[[INID NN]]` marker before each bibliographic field of the front page
/// (`patent::inid`): the paragraphs of the first page (all cover pages, or page 1), and on the
/// page after it the fields that page 1 opened and it carries on (US 9,977,536 B2: `(51)`,
/// `(52)`, `(56)` again on page 2; KR: `(52)`, `(72)`), printed with both brackets, two at
/// least. Not past a drawing sheet: a long US grant has no `[[page 2]]` (its text pages
/// follow the drawings), and `Priority Signals.` opening a paragraph of its description was
/// marked as a field.
fn tag_inid(paragraphs: &mut [Paragraph]) {
    let mut found: Vec<(usize, Vec<(usize, u32)>)> = Vec::new();
    let mut next_page: Vec<(usize, Vec<(usize, u32)>)> = Vec::new();
    let mut pages_seen = 0;
    for (i, p) in paragraphs.iter().enumerate() {
        let mut stop = false;
        for m in &p.markers {
            if let Marker::Page(n) = m {
                // Cover pages are all front page (a WO pamphlet's `[[cover page 2]]` with the
                // rest of `(84)` and the abstract `(57)`).
                if pages_seen == 1 && n.starts_with("cover page") {
                    continue;
                }
                pages_seen += 1;
                // The second page: a text page carries the front page on, anything else
                // (a drawing sheet) ends it; the third ends it.
                stop |= pages_seen > 2 || (pages_seen == 2 && !n.starts_with("page "));
            }
        }
        if stop {
            break;
        }
        let sheet = p
            .markers
            .iter()
            .any(|m| matches!(m, Marker::Page(n) if n.starts_with("drawing")));
        if p.raw || p.office || sheet {
            continue;
        }
        let fields = crate::pipeline::patent::inid::fields(&p.text);
        if pages_seen <= 1 {
            found.push((i, fields));
        } else {
            next_page.push((i, fields));
        }
    }
    // A front page has two fields or more: a page 1 of description with one stray code
    // (a French A1 begins with its description) gets none.
    if found.iter().map(|(_, f)| f.len()).sum::<usize>() < 2 {
        return;
    }
    let opened: Vec<u32> = found
        .iter()
        .flat_map(|(_, f)| f.iter().map(|x| x.1))
        .collect();
    for (i, fields) in &mut next_page {
        let text = &paragraphs[*i].text;
        fields.retain(|&(at, code)| {
            let token = text[at..].split_whitespace().next().unwrap_or("");
            opened.contains(&code) && crate::pipeline::patent::inid::printed(token) == Some(code)
        });
    }
    if next_page.iter().map(|(_, f)| f.len()).sum::<usize>() >= 2 {
        found.extend(next_page);
    }
    for (i, fields) in found {
        let p = &mut paragraphs[i];
        // From the end, so earlier offsets stay valid.
        for &(at, code) in fields.iter().rev() {
            let lead = p.text[..at].chars().filter(|&c| c == MARK).count();
            p.text.insert_str(at, &format!("{MARK} "));
            p.markers.insert(lead, Marker::Inid(code));
        }
    }
}

/// Puts a `[[claim N]]` marker at the start of each claim (`claims::claim_starts`), after
/// the page and column markers already there.
fn tag_claims(paragraphs: &mut Vec<Paragraph>, mermaid: bool) {
    let visible: Vec<String> = paragraphs
        .iter()
        .map(|p| {
            if p.raw {
                String::new()
            } else {
                visible_text(&p.text).trim_start().to_string()
            }
        })
        .collect();
    let texts: Vec<&str> = visible.iter().map(String::as_str).collect();
    let sets = claims::claim_sets(&texts);
    // Each set's tree, from what each claim refers back to: its paragraphs up to the next
    // claim (the last claim: its first paragraph, as what follows may be another section).
    let mut trees: Vec<(usize, String, String)> = Vec::new();
    for set in &sets {
        let whole: Vec<String> = set
            .iter()
            .enumerate()
            .map(|(k, &(at, _))| {
                let end = set.get(k + 1).map_or(at + 1, |&(next, _)| next);
                texts[at..end].join(" ")
            })
            .collect();
        let deps: Vec<(u32, Vec<u32>)> = set
            .iter()
            .zip(&whole)
            .map(|(&(_, n), text)| (n, claims::references(text, n)))
            .collect();
        // Independent claims of another category defined by reference (PLAN 17), with the
        // first paragraph of each claim they refer to.
        let first: std::collections::HashMap<u32, &str> =
            set.iter().map(|&(at, n)| (n, texts[at])).collect();
        let by_reference: Vec<u32> = whole
            .iter()
            .zip(&deps)
            .filter(|(text, (_, refs))| {
                let referenced: Vec<&str> =
                    refs.iter().filter_map(|r| first.get(r).copied()).collect();
                !refs.is_empty() && claims::other_category(text, &referenced)
            })
            .map(|(_, (n, _))| *n)
            .collect();
        trees.push((
            set[0].0,
            claims::tree(&deps, &by_reference),
            claims::tree_mermaid(&deps, &by_reference),
        ));
    }
    for set in &sets {
        for &(at, n) in set {
            let p = &mut paragraphs[at];
            // Leading markers (`MARK MARK text`) stay first; the claim's comes after them.
            let rest = p.text.trim_start_matches([MARK, ' ']);
            let lead = p.text.len() - rest.len();
            let lead = p.text[..lead].chars().filter(|&c| c == MARK).count();
            p.text = format!("{} {rest}", marks(lead + 1));
            p.markers.insert(lead, Marker::Claim(n));
        }
    }
    // The tree goes just before the set's first claim (later sets first, so the indices
    // of earlier ones hold).
    for (at, tree, chart) in trees.into_iter().rev() {
        // With the mermaid switch, the tree also as a chart (after the line).
        if mermaid {
            paragraphs.insert(
                at,
                Paragraph {
                    text: format!("```mermaid\n{chart}```"),
                    markers: Vec::new(),
                    raw: true,
                    office: false,
                },
            );
        }
        paragraphs.insert(
            at,
            Paragraph {
                text: format!("{MARK} {tree}"),
                markers: vec![Marker::ClaimTree],
                raw: false,
                office: false,
            },
        );
    }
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

/// A drawing sheet in one line (ADR-0041): `FIG. 2, FIG. 3. Reference signs: 10 body;
/// 12 first detection unit. Other numerals: 15. Words: Prior Art`.
fn describe(s: &crate::pipeline::patent::drawings::Sheet) -> String {
    // Several figures: each with its own reference signs, numerals and words.
    if !s.parts.is_empty() {
        return s
            .parts
            .iter()
            .map(|p| {
                let (note, words) = annotation(&p.words);
                let mut out = vec![format!("{}{note}", tag(&p.figure))];
                let p = crate::pipeline::patent::drawings::Part { words, ..p.clone() };
                let signs: Vec<String> = s
                    .legend
                    .iter()
                    .filter(|(n, _)| p.numerals.contains(n))
                    .map(|(n, t)| format!("{n} {t}"))
                    .collect();
                if !signs.is_empty() {
                    out.push(format!("Reference signs: {}", signs.join("; ")));
                }
                let other: Vec<&str> = p
                    .numerals
                    .iter()
                    .filter(|n| !s.legend.iter().any(|(m, _)| m == *n))
                    .map(String::as_str)
                    .collect();
                if !other.is_empty() {
                    out.push(format!("Other numerals: {}", other.join(", ")));
                }
                if !p.words.is_empty() {
                    out.push(format!("Words: {}", p.words.join(" ")));
                }
                out.join(". ")
            })
            .collect::<Vec<_>>()
            .join(". ");
    }
    let mut parts = Vec::new();
    let (note, words) = annotation(&s.words);
    if !s.figures.is_empty() {
        let tags: Vec<String> = s.figures.iter().map(|f| tag(f)).collect();
        parts.push(format!("{}{note}", tags.join(" ")));
    }
    if !s.legend.is_empty() {
        let signs: Vec<String> = s.legend.iter().map(|(n, t)| format!("{n} {t}")).collect();
        parts.push(format!("Reference signs: {}", signs.join("; ")));
    }
    let other: Vec<&str> = s
        .numerals
        .iter()
        .filter(|n| !s.legend.iter().any(|(m, _)| m == *n))
        .map(String::as_str)
        .collect();
    if !other.is_empty() {
        parts.push(format!("Other numerals: {}", other.join(", ")));
    }
    if !words.is_empty() {
        parts.push(format!("Words: {}", words.join(" ")));
    }
    parts.join(". ")
}

/// A figure label as a tag (owner): `FIG. 3A` → `[[FIG. 3A]]`, searchable apart from the
/// description's "as shown in FIG. 3A".
fn tag(figure: &str) -> String {
    format!("[[{figure}]]")
}

/// A figure's annotation printed with its label (`(Prior Art)`, `PRIOR ART`, `Related Art`,
/// `Conventional Art`), out of the sheet's words: ` (Prior Art)` and the words left.
fn annotation(words: &[String]) -> (String, Vec<String>) {
    for (i, pair) in words.windows(2).enumerate() {
        let a = pair[0].trim_matches(|c: char| !c.is_alphanumeric());
        let b = pair[1].trim_matches(|c: char| !c.is_alphanumeric());
        if b.eq_ignore_ascii_case("art")
            && ["prior", "related", "conventional"]
                .iter()
                .any(|k| a.eq_ignore_ascii_case(k))
        {
            let title = |w: &str| {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase())
                    .unwrap_or_default()
            };
            let rest = words
                .iter()
                .enumerate()
                .filter(|(k, _)| *k != i && *k != i + 1)
                .map(|(_, w)| w.clone())
                .collect();
            return (format!(" ({} {})", title(a), title(b)), rest);
        }
    }
    (String::new(), words.to_vec())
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

    fn para(t: &str) -> Paragraph {
        Paragraph {
            text: t.to_string(),
            markers: Vec::new(),
            raw: false,
            office: false,
        }
    }

    #[test]
    fn a_damaged_paragraph_label_starts_its_paragraph_again() {
        let mut p = vec![
            para("[0176] First sentence. .0177] Second paragraph text."),
            para("[0178] Third."),
        ];
        split_damaged_labels(&mut p);
        let t: Vec<&str> = p.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(
            t,
            [
                "[0176] First sentence.",
                "[0177] Second paragraph text.",
                "[0178] Third."
            ]
        );
        // A plain number in a sentence stays.
        let mut p = vec![para("[0010] It is 0011 mm. Next."), para("[0012] x")];
        split_damaged_labels(&mut p);
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn claims_run_together_are_split_at_the_missing_label() {
        let mut p = vec![
            para("Claims"),
            para("1. A device comprising a part."),
            para("2. The device of claim 1. 3. The device of claim 2, wherein x."),
            para("4. The device of claim 3."),
        ];
        split_run_together_claims(&mut p);
        let t: Vec<&str> = p.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(
            t[2..],
            [
                "2. The device of claim 1.",
                "3. The device of claim 2, wherein x.",
                "4. The device of claim 3."
            ]
        );
    }

    #[test]
    fn damaged_or_spaced_claim_labels_split_too() {
        let split = |paras: &[&str]| -> Vec<String> {
            let mut p: Vec<Paragraph> = paras.iter().map(|t| para(t)).collect();
            split_run_together_claims(&mut p);
            p.iter().map(|p| p.text.clone()).collect()
        };
        // A comma for the full stop (WO2005011681).
        let t = split(&[
            "1. A compound of formula I.",
            "3. A compound as claimed in claim 1, wherein R is H. 4, A compound as claimed in claim 1.",
            "5. A compound as claimed in claim 4.",
        ]);
        assert_eq!(t[2], "4. A compound as claimed in claim 1.");
        // A mark of noise before the number (EP 19193791 CLMS).
        let t = split(&[
            "1. A terminal.",
            "2. The terminal of claim 1.",
            "~ 3. The terminal of claim 2.",
            "4. The terminal of claim 3.",
        ]);
        assert_eq!(t[2], "3. The terminal of claim 2.");
        // KR: `청구항 N` with a space, deleted claims on one line (KR 10-1444091 B1).
        let t = split(&[
            "청구항 1 이동 단말기.",
            "청구항 2 제1 항에 있어서.",
            "청구항 3 삭제청구항 4 삭제청구항 5 제1 항에 있어서.",
            "청구항 6 제1 항에 있어서.",
        ]);
        assert_eq!(
            t[2..5],
            [
                "청구항 3 삭제",
                "청구항 4 삭제",
                "청구항 5 제1 항에 있어서."
            ]
        );
    }

    use super::*;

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

    #[test]
    fn prior_art_goes_with_the_figure_tag() {
        let words: Vec<String> = ["Memory", "ROM", "Prior", "Art"]
            .iter()
            .map(|w| w.to_string())
            .collect();
        let (note, rest) = super::annotation(&words);
        assert_eq!(note, " (Prior Art)");
        assert_eq!(rest, ["Memory", "ROM"]);
        assert_eq!(super::tag("FIG. 3A"), "[[FIG. 3A]]");
    }
    use crate::pipeline::layout::{Block, Evidence};
    use crate::pipeline::ocr::{Line, Word};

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
