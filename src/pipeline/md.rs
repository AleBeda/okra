//! The Markdown output (ADR-0024): the same text as the `.txt`, with each page under a
//! `## Page N` heading instead of a form feed and `[page N]` marker. Text that Markdown
//! would read as formatting is escaped.

use crate::eval::dehyphenate;
use crate::pipeline::txt::PageContent;

pub fn render(pages: &[PageContent]) -> String {
    let mut out = String::new();
    for (i, page) in pages.iter().enumerate() {
        out += &format!("## Page {}\n\n", i + 1);
        match page {
            PageContent::Ocr(text) => {
                for p in &text.paragraphs {
                    let lines: Vec<String> = p.lines.iter().map(|l| l.text()).collect();
                    let joined = dehyphenate(&lines.join("\n"));
                    out += &escape(&joined.split_whitespace().collect::<Vec<_>>().join(" "));
                    out += "\n\n";
                }
            }
            PageContent::Extracted(text) => {
                for line in text.trim_end().lines() {
                    out += &escape(line.trim_end());
                    out += "\n";
                }
                out += "\n";
            }
        }
    }
    out
}

/// Escapes inline markup characters, and line starts that would make a heading, quote,
/// list item or rule.
fn escape(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '<' | '|') {
            out.push('\\');
        }
        out.push(c);
    }
    let digits = out.chars().take_while(char::is_ascii_digit).count();
    let rest = &out[digits..];
    if digits > 0 && (rest.starts_with(". ") || rest.starts_with(") ")) {
        out.insert(digits, '\\');
    } else if out.starts_with(['#', '>', '-', '+', '=']) {
        out.insert(0, '\\');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Line, PageText, Paragraph, Word};

    #[test]
    fn pages_get_headings_and_markup_is_escaped() {
        let words = ["[0012]", "A", "*b*", "embodi-"].map(|t| Word {
            text: t.to_string(),
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
        });
        let page = PageText {
            width: 1,
            height: 1,
            paragraphs: vec![Paragraph {
                lines: vec![
                    Line {
                        words: words.to_vec(),
                    },
                    Line {
                        words: vec![Word {
                            text: "ment.".into(),
                            ..words[0].clone()
                        }],
                    },
                ],
            }],
        };
        let out = render(&[
            PageContent::Ocr(&page),
            PageContent::Extracted("# 5\n1. claim\n"),
        ]);
        assert_eq!(
            out,
            "## Page 1\n\n[0012] A \\*b\\* embodiment.\n\n## Page 2\n\n\\# 5\n1\\. claim\n\n"
        );
    }
}
