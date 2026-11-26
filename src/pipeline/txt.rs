//! The `.txt` output (ADR-0006).
//!
//! Format: each page starts with a form feed (except the first) and a marker line with the
//! printed page number (`[page N]`, else the physical index; ADR-0017); a `[col. N]` line
//! before each column on pages that have column numbers instead of page numbers; then one
//! line per paragraph, with hyphens at line ends rejoined, and a blank line between
//! paragraphs. Line numbers, running headers and footers are left out (ADR-0027).
//! Born-digital pages contribute their extracted text (ADR-0015).

use crate::eval::dehyphenate;
use crate::pipeline::layout::PageLayout;

pub enum PageContent<'a> {
    Ocr(&'a PageLayout),
    Extracted(&'a str),
}

impl PageContent<'_> {
    /// The page number for the marker: the printed one, else the physical `index` (1-based).
    pub fn label(&self, index: usize) -> String {
        match self {
            PageContent::Ocr(l) => l.page_label.clone(),
            PageContent::Extracted(_) => None,
        }
        .unwrap_or_else(|| index.to_string())
    }
}

/// A page's text, shared by the `.txt` and Markdown writers.
#[derive(Debug, PartialEq)]
pub enum Item {
    Column(u32),
    Paragraph(String),
}

/// Body paragraphs in reading order, with continued blocks joined to the paragraph they
/// continue and hyphens at line ends rejoined.
pub fn items(layout: &PageLayout) -> Vec<Item> {
    let mut out = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let flush = |cur: &mut Vec<String>, out: &mut Vec<Item>| {
        if !cur.is_empty() {
            let joined = dehyphenate(&cur.join("\n"));
            out.push(Item::Paragraph(
                joined.split_whitespace().collect::<Vec<_>>().join(" "),
            ));
            cur.clear();
        }
    };
    for b in &layout.body {
        if !b.continues || b.column_label.is_some() {
            flush(&mut cur, &mut out);
        }
        if let Some(c) = b.column_label {
            out.push(Item::Column(c));
        }
        cur.extend(b.lines.iter().map(|l| l.text()));
    }
    flush(&mut cur, &mut out);
    out
}

pub fn render(pages: &[PageContent]) -> String {
    let mut out = String::new();
    for (i, page) in pages.iter().enumerate() {
        if i > 0 {
            out.push('\x0c');
        }
        out += &format!("[page {}]\n", page.label(i + 1));
        match page {
            PageContent::Ocr(layout) => {
                for item in items(layout) {
                    match item {
                        Item::Column(c) => out += &format!("[col. {c}]\n"),
                        Item::Paragraph(p) => {
                            out += &p;
                            out += "\n\n";
                        }
                    }
                }
            }
            PageContent::Extracted(text) => {
                out += text.trim_end();
                out += "\n\n";
            }
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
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
                })
                .collect(),
        }
    }

    pub fn block(lines: Vec<Line>, continues: bool, column_label: Option<u32>) -> Block {
        Block {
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
            page_label: page_label.map(String::from),
            evidence: Evidence::default(),
        }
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
        let out = render(&[
            PageContent::Ocr(&page),
            PageContent::Extracted("born digital\n"),
        ]);
        assert_eq!(
            out,
            "[page 7]\n[0012] The embodiment works across columns.\n\nNext.\n\n\x0c[page 2]\nborn digital\n\n"
        );
    }

    #[test]
    fn column_markers_split_paragraphs() {
        let page = layout(
            vec![
                block(vec![line(&["a", "server", "310,", "a"])], false, Some(13)),
                block(vec![line(&["mobile", "terminal"])], true, Some(14)),
            ],
            None,
        );
        assert_eq!(
            render(&[PageContent::Ocr(&page)]),
            "[page 1]\n[col. 13]\na server 310, a\n\n[col. 14]\nmobile terminal\n\n"
        );
    }
}
