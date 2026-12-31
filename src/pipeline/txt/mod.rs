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
mod flow;
mod inserts;
mod rules;
mod wording;

pub use declaration::declaration;
pub use drawings::ChartRepair;

use flow::Flow;

use crate::pipeline::content::sections;
use crate::pipeline::kind::Kind;
use crate::pipeline::layout::{PageLayout, digital::cjk, pages::PageNumber};
use crate::pipeline::repair::signs;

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
    fn new(text: String, markers: Vec<Marker>) -> Paragraph {
        Paragraph {
            text,
            markers,
            raw: false,
            office: false,
        }
    }

    /// The bullet a line opens with, after its markers, as one of okra's two (ADR-0217), set in
    /// by two spaces for each item it is under. For Markdown (`md`) always the first, also for a
    /// printed dash, moved before the markers, where a list item's sign must stand.
    pub(crate) fn one_bullet(&mut self, md: bool) {
        if self.raw || self.verbatim() {
            return;
        }
        let line = |line: &str| {
            let lead = line
                .find(|c: char| !matches!(c, MARK | DEL_OPEN | INS_OPEN | UNDER | ' '))
                .unwrap_or(line.len());
            let (marks, rest) = line.split_at(lead);
            let spaces = marks.len() - marks.trim_start_matches(' ').len();
            let indent = " ".repeat(spaces + 2 * marks.matches(UNDER).count());
            let marks = marks.trim_start().replace(UNDER, "");
            let item = signs::item(rest).or_else(|| {
                let (sign, item) = rest.split_once(' ')?;
                let listed = !indent.is_empty() && signs::sub_sign(sign)
                    || md && signs::dash_item(rest).is_some();
                listed.then_some((sign, item))
            });
            match item {
                Some((_, item)) if md => format!("{indent}{} {marks}{item}", signs::BULLET),
                Some((sign, item)) => {
                    let sign = if sign == "o" { signs::RING } else { sign };
                    format!("{indent}{marks}{sign} {item}")
                }
                None => line.to_string(),
            }
        };
        self.text = self
            .text
            .split('\n')
            .map(line)
            .collect::<Vec<_>>()
            .join("\n");
    }

    /// Code and tables are written as they are: no escaping.
    fn verbatim(&self) -> bool {
        self.markers.contains(&Marker::Code)
            || self.markers.contains(&Marker::Table)
            || self.markers.contains(&Marker::Sequences)
    }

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
        let verbatim = self.verbatim();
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

/// Stands before a list item's bullet, once for each item it is under (`flow::Lists`).
const UNDER: char = '\u{E005}';

/// A paragraph's text as the rules read it: without marker stand-ins.
fn visible_text(text: &str) -> String {
    text.chars()
        .filter(|&c| {
            !matches!(
                c,
                MARK | DEL_OPEN | DEL_CLOSE | INS_OPEN | INS_CLOSE | UNDER
            )
        })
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
    let mut flow = Flow::new(pages, opts);
    for (i, page) in pages.iter().enumerate() {
        flow.page(i, page);
    }
    let mut out = flow.finish();
    rules::apply(&mut out, pages, opts);
    out.iter_mut().for_each(|p| p.one_bullet(false));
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
    fn a_structure_beside_another_leaves_its_lines_out() {
        let at = |words: &[&str], y: f32| {
            let mut l = line(words);
            for w in &mut l.words {
                (w.x0, w.y0, w.x1, w.y1) = (20.0, y, 80.0, y + 10.0);
            }
            l
        };
        let structure = |bbox: [f32; 4]| crate::pipeline::content::chem::Structure {
            bbox,
            rings: (1, 0),
            smiles: None,
        };
        // Two lines read in the left structure; the right one has none and stands before the
        // second (WO 2005/011681 A1 p. 34: that line was written once more, as text).
        let lines = vec![at(&["O", "N"], 10.0), at(&["—", "0"], 40.0)];
        let mut page = layout(vec![block(lines, false, None)], None);
        page.structures = vec![
            structure([0.0, 0.0, 100.0, 100.0]),
            structure([120.0, 30.0, 220.0, 100.0]),
        ];
        // Not on the document's first page, where a drawing may be a logo.
        let first = PageContent::Extracted("Scheme 3");
        assert_eq!(
            body(&[first, PageContent::Layout(&page)]),
            "[[page 1]] Scheme 3\n\n[[page 2]] [[chemical structure]]\n\n\
             [[chemical structure]]\n\n"
        );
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
