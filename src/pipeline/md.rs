//! The Markdown output (ADR-0024, ADR-0032): the same text as the `.txt`, with the page
//! and column markers in backticks (`` `[[page 5]]` ``): set off as code when rendered,
//! never read as wiki links (Obsidian), and the same search string `[[page 5]]` as in the
//! `.txt`. Text that Markdown would read as formatting is escaped.

use crate::pipeline::txt::{Marker, Options, PageContent, declaration, paragraphs};
use std::path::{Path, PathBuf};

/// The Markdown file for the PDF named `source`.
pub fn render(pages: &[PageContent], source: &str, opts: &Options) -> String {
    let paragraphs = paragraphs(pages, opts);
    let mut out = declaration(source, &paragraphs, true) + "\n\n";
    for p in paragraphs {
        out += &p.render(escape, |m: &Marker| match m {
            // A fenced block, so code is shown as written (`<complexType>` is not HTML).
            Marker::Code => format!("`{}`\n```", m.text()),
            Marker::EndCode => "```".into(),
            Marker::Sequences => format!("`{}`\n```", m.text()),
            Marker::EndSequences => "```".into(),
            // A pipe table needs blank lines around it.
            Marker::Table => format!("`{}`\n", m.text()),
            Marker::EndTable => format!("\n`{}`", m.text()),
            // LaTeX read (`--latex`): a display formula Markdown viewers typeset.
            Marker::Formula(n, Some(latex)) => format!(
                "`{}`\n\n$$\n{latex}\n$$",
                Marker::Formula(n.clone(), None).text()
            ),
            _ => format!("`{}`", m.text()),
        });
        out += "\n\n";
    }
    crate::pipeline::txt::finish_marks(out, opts.critic_markup, opts.kind)
}

/// `X.md`, `X.md.txt` or `X_md.txt` (for tools that refuse `.md` uploads).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum, serde::Serialize, serde::Deserialize,
)]
pub enum MdName {
    #[value(name = "md")]
    #[serde(rename = "md")]
    Md,
    #[value(name = "md.txt")]
    #[serde(rename = "md.txt")]
    MdTxt,
    #[value(name = "_md.txt")]
    #[serde(rename = "_md.txt")]
    UnderscoreMdTxt,
}

impl MdName {
    /// The Markdown path for the output PDF `pdf`.
    pub fn path(self, pdf: &Path) -> PathBuf {
        let stem = pdf.with_extension("");
        let mut name = stem.into_os_string();
        name.push(match self {
            MdName::Md => ".md",
            MdName::MdTxt => ".md.txt",
            MdName::UnderscoreMdTxt => "_md.txt",
        });
        PathBuf::from(name)
    }
}

/// Escapes inline markup characters, and (`line_start`) line starts that would make a
/// heading, quote, list item or rule.
fn escape(line: &str, line_start: bool) -> String {
    let out = escape_markup(line, line_start);
    // Figure tags in drawing-sheet lines (`[[FIG. 3]]`) in backticks like the other tags.
    if !out.contains("[[FIG. ") {
        return out;
    }
    let mut res = String::with_capacity(out.len() + 8);
    let mut rest = out.as_str();
    while let Some(i) = rest.find("[[FIG. ") {
        let Some(j) = rest[i..].find("]]") else { break };
        res.push_str(&rest[..i]);
        res.push('`');
        res.push_str(&rest[i..i + j + 2]);
        res.push('`');
        rest = &rest[i + j + 2..];
    }
    res.push_str(rest);
    res
}

fn escape_markup(line: &str, line_start: bool) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '<' | '|') {
            out.push('\\');
        }
        out.push(c);
    }
    if !line_start {
        return out;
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

    #[test]
    fn figure_tags_in_backticks() {
        assert_eq!(
            escape("[[FIG. 3]] (Prior Art). Words: a_b", false),
            "`[[FIG. 3]]` (Prior Art). Words: a\\_b"
        );
    }
    use crate::pipeline::txt::tests::{block, layout, line};

    #[test]
    fn markdown_names() {
        let pdf = Path::new("dir/US123.ocr.pdf");
        assert_eq!(MdName::Md.path(pdf), Path::new("dir/US123.ocr.md"));
        assert_eq!(MdName::MdTxt.path(pdf), Path::new("dir/US123.ocr.md.txt"));
        assert_eq!(
            MdName::UnderscoreMdTxt.path(pdf),
            Path::new("dir/US123.ocr_md.txt")
        );
    }

    #[test]
    fn markers_in_backticks_and_markup_escaped() {
        let page = layout(
            vec![
                block(
                    vec![line(&["[0012]", "A", "*b*", "embodi-"]), line(&["ment."])],
                    false,
                    None,
                ),
                block(vec![line(&["#", "x"])], false, Some(14)),
            ],
            None,
        );
        let out = render(
            &[
                PageContent::Layout(&page),
                PageContent::Extracted("# 5\n1. claim\n"),
            ],
            "X.pdf",
            &Options::default(),
        );
        let (first, rest) = out.split_once("\n\n").unwrap();
        assert!(first.starts_with("<!-- X.pdf as text") && first.ends_with(" -->"));
        assert_eq!(
            rest,
            "`[[page 1]]` [0012] A \\*b\\* embodiment.\n\n`[[col. 14]]` # x\n\n\
             `[[page 2]]` # 5\n1\\. claim\n\n"
        );
    }
}
