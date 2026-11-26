//! The `.txt` output (ADR-0006).
//!
//! Format: each page starts with a form feed (except the first) and a marker line with the
//! printed page number (`[page N]`; `[cover page k]` for the unnumbered pages at the start
//! of a numbered document; else the physical index; ADR-0017, ADR-0027); then one line per
//! paragraph, with hyphens at line ends rejoined, and a blank line between paragraphs. On
//! pages with column numbers instead of page numbers, a `[col. N]` marker starts each
//! column: on its own line before a paragraph, or inside a paragraph that runs over the
//! column break, so line counts stay right. Line numbers, running headers and footers are
//! left out (ADR-0027). Born-digital pages go through the same layout analysis from their
//! own text (ADR-0015); only pages whose text can't be mapped give the raw extraction.

use crate::eval::dehyphenate;
use crate::pipeline::layout::{PageLayout, digital::cjk, pages::PageNumber};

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

/// A page's text, shared by the `.txt` and Markdown writers.
#[derive(Debug, PartialEq)]
pub enum Item {
    Column(u32),
    Paragraph(String),
}

/// Body paragraphs in reading order, with continued blocks joined to the paragraph they
/// continue and hyphens at line ends rejoined. A column marker inside a joined paragraph
/// goes where the new column starts, or after the word that a hyphen splits across it.
pub fn items(layout: &PageLayout) -> Vec<Item> {
    let mut out = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let flush = |cur: &mut Vec<String>, out: &mut Vec<Item>| {
        if !cur.is_empty() {
            let joined = dehyphenate(&join_lines(cur));
            out.push(Item::Paragraph(
                joined.split_whitespace().collect::<Vec<_>>().join(" "),
            ));
            cur.clear();
        }
    };
    for b in &layout.body {
        let mut lines: Vec<String> = b.lines.iter().map(|l| l.text()).collect();
        if b.continues && !cur.is_empty() {
            if let Some(c) = b.column_label {
                let marker = format!("[col. {c}]");
                let hyphen = cur.last().is_some_and(|l| l.ends_with(['-', '–']));
                let first = &mut lines[0];
                *first = match first.split_once(' ') {
                    Some((word, rest)) if hyphen => format!("{word} {marker} {rest}"),
                    None if hyphen => format!("{first} {marker}"),
                    _ => format!("{marker} {first}"),
                };
            }
        } else {
            flush(&mut cur, &mut out);
            if let Some(c) = b.column_label {
                out.push(Item::Column(c));
            }
        }
        cur.extend(lines);
    }
    flush(&mut cur, &mut out);
    out
}

/// Joins a paragraph's lines with line breaks, except between two CJK characters, which
/// are written without a space (Chinese and Japanese don't separate words).
fn join_lines(lines: &[String]) -> String {
    let mut out = String::new();
    for l in lines {
        let cjk_break = out.chars().last().is_some_and(cjk) && l.chars().next().is_some_and(cjk);
        if !out.is_empty() && !cjk_break {
            out.push('\n');
        }
        out += l;
    }
    out
}

pub fn render(pages: &[PageContent]) -> String {
    let mut out = String::new();
    for (i, page) in pages.iter().enumerate() {
        if i > 0 {
            out.push('\x0c');
        }
        out += &format!("[{}]\n", page.marker(i + 1));
        match page {
            PageContent::Layout(layout) => {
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
            header: vec![],
            footer: vec![],
            page_label: page_label.map(|n| PageNumber::Printed(n.into())),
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
            PageContent::Layout(&page),
            PageContent::Extracted("born digital\n"),
        ]);
        assert_eq!(
            out,
            "[page 7]\n[0012] The embodiment works across columns.\n\nNext.\n\n\x0c[page 2]\nborn digital\n\n"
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
            render(&[PageContent::Layout(&page)]),
            "[page 1]\n国际申请日为2013年 Next\n\n"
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
            render(&[PageContent::Layout(&page)]),
            "[page 1]\n[col. 13]\nEach BS.\n\na server 310, a [col. 14] mobile terminal may typ-\n\nNext.\n\n"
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
            render(&[PageContent::Layout(&page)]),
            "[page 1]\nunit may typically [col. 14] include\n\n"
        );
        let mut cover = layout(vec![], None);
        cover.page_label = Some(PageNumber::Cover(2));
        assert_eq!(render(&[PageContent::Layout(&cover)]), "[cover page 2]\n");
    }
}
