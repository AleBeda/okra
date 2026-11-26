//! The Markdown output (ADR-0024): the same text as the `.txt`, with each page under a
//! `## Page N` heading (`### Column N` for column markers) instead of a form feed and `[page N]` marker. Text that Markdown
//! would read as formatting is escaped.

use crate::pipeline::txt::{Item, PageContent, items};

pub fn render(pages: &[PageContent]) -> String {
    let mut out = String::new();
    for (i, page) in pages.iter().enumerate() {
        let marker = page.marker(i + 1);
        let mut chars = marker.chars();
        let heading: String = chars
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .chain(chars)
            .collect();
        out += &format!("## {heading}\n\n");
        match page {
            PageContent::Layout(layout) => {
                for item in items(layout) {
                    match item {
                        Item::Column(c) => out += &format!("### Column {c}\n\n"),
                        Item::Paragraph(p) => {
                            out += &escape(&p);
                            out += "\n\n";
                        }
                    }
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
    use crate::pipeline::txt::tests::{block, layout, line};

    #[test]
    fn pages_get_headings_and_markup_is_escaped() {
        let page = layout(
            vec![
                block(
                    vec![line(&["[0012]", "A", "*b*", "embodi-"]), line(&["ment."])],
                    false,
                    None,
                ),
                block(vec![line(&["x"])], false, Some(14)),
            ],
            None,
        );
        let out = render(&[
            PageContent::Layout(&page),
            PageContent::Extracted("# 5\n1. claim\n"),
        ]);
        assert_eq!(
            out,
            "## Page 1\n\n[0012] A \\*b\\* embodiment.\n\n### Column 14\n\nx\n\n## Page 2\n\n\\# 5\n1\\. claim\n\n"
        );
    }
}
