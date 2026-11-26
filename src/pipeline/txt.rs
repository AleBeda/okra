//! The `.txt` output (ADR-0006).
//!
//! Format: each page starts with a form feed (except the first) and a marker line with the
//! page number (`[page N]`); then one line per paragraph, with hyphens at line ends
//! rejoined, and a blank line between paragraphs. Born-digital pages contribute their
//! extracted text (ADR-0015).
//!
//! For now the marker is the physical page index; printed page numbers and US column
//! markers (ADR-0017) come with the layout engine.

use crate::eval::dehyphenate;
use crate::pipeline::ocr::PageText;

pub enum PageContent<'a> {
    Ocr(&'a PageText),
    Extracted(&'a str),
}

pub fn render(pages: &[PageContent]) -> String {
    let mut out = String::new();
    for (i, page) in pages.iter().enumerate() {
        if i > 0 {
            out.push('\x0c');
        }
        out += &format!("[page {}]\n", i + 1);
        match page {
            PageContent::Ocr(text) => {
                for p in &text.paragraphs {
                    let lines: Vec<String> = p.lines.iter().map(|l| l.text()).collect();
                    let joined = dehyphenate(&lines.join("\n"));
                    out += &joined.split_whitespace().collect::<Vec<_>>().join(" ");
                    out += "\n\n";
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
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Line, Paragraph, Word};

    fn line(words: &[&str]) -> Line {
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

    #[test]
    fn paragraphs_are_joined_and_pages_marked() {
        let page = PageText {
            width: 1,
            height: 1,
            paragraphs: vec![
                Paragraph {
                    lines: vec![
                        line(&["[0012]", "The", "embodi-"]),
                        line(&["ment", "works."]),
                    ],
                },
                Paragraph {
                    lines: vec![line(&["Next."])],
                },
            ],
        };
        let out = render(&[
            PageContent::Ocr(&page),
            PageContent::Extracted("born digital\n"),
        ]);
        assert_eq!(
            out,
            "[page 1]\n[0012] The embodiment works.\n\nNext.\n\n\x0c[page 2]\nborn digital\n\n"
        );
    }
}
