//! `okra compare` (owner, 2026-12-03; PLAN item 14): an okra transcription against another
//! text of the same document (a patent office's text layer or XML, an older okra output), without
//! either being the truth. Both sides are loaded page by page (`load`), stripped of page
//! furniture and okra's markup (`clean`), which is counted for the summary but not compared,
//! measured for structure (paragraph numbers and claims, `structure`), and aligned word by word
//! on anchors that keep a local difference local (`align`). The report lists the differences
//! with context and sums them up (`report`).

pub mod align;
pub mod batch;
pub mod clean;
pub mod decisions;
pub mod errors;
pub mod html;
pub mod patterns;
pub mod report;
pub mod review;
pub mod structure;
pub mod xml;

use anyhow::{Context, Result, bail};
use pdfium_render::prelude::Pdfium;
use std::path::Path;

/// One side of a comparison: its pages' raw text, as loaded.
pub struct Side {
    /// What the report calls it (the file name).
    pub label: String,
    /// An okra output (its first line says so): its markup is okra's own.
    pub okra: bool,
    /// The pages' text, with a label each (`p. 4` printed, `sheet 3` physical).
    pub pages: Vec<(String, String)>,
}

/// Everything the report needs about one comparison.
pub struct Comparison {
    pub sides: [Side; 2],
    pub cleaned: [clean::Cleaned; 2],
    pub structure: [structure::Structure; 2],
    pub alignment: align::Alignment,
    /// Decisions from the review page, when given (`--decisions`).
    pub review: Option<decisions::Review>,
}

/// Compares two files: okra's `.txt`/`.md`, plain text, office XML, or a PDF's text layer
/// (`pdfium` needed for PDFs; it can be bound only once per process). Drawing sheets are
/// compared only with `drawings`.
pub fn compare(a: &Path, b: &Path, pdfium: Option<&Pdfium>, drawings: bool) -> Result<Comparison> {
    let sides = [load(a, pdfium)?, load(b, pdfium)?];
    let cleaned = [
        clean::clean(&sides[0], drawings),
        clean::clean(&sides[1], drawings),
    ];
    let structure = [structure::measure(&sides[0]), structure::measure(&sides[1])];
    let alignment = align::align(&cleaned[0], &cleaned[1]);
    Ok(Comparison {
        sides,
        cleaned,
        structure,
        alignment,
        review: None,
    })
}

/// The PDF to cut review snippets from and the side whose words its text layer holds:
/// `scan` if given (the side it is, else okra's side), else an input that is a PDF, else
/// okra's output PDF next to its text (`X.txt` → `X.pdf`).
pub fn scan_for_review(
    first: &Path,
    second: &Path,
    okra_side: usize,
    scan: Option<&Path>,
) -> Option<(std::path::PathBuf, usize)> {
    let is_pdf = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if let Some(s) = scan {
        let side = if s == second {
            1
        } else if s == first {
            0
        } else {
            okra_side
        };
        return Some((s.to_path_buf(), side));
    }
    if is_pdf(second) {
        return Some((second.to_path_buf(), 1));
    }
    if is_pdf(first) {
        return Some((first.to_path_buf(), 0));
    }
    let okra_path = if okra_side == 0 { first } else { second };
    let name = okra_path.file_name()?.to_string_lossy().into_owned();
    let stem = ["_md.txt", ".md.txt", ".txt", ".md"]
        .iter()
        .find_map(|e| name.strip_suffix(e))?;
    let pdf = okra_path.with_file_name(format!("{stem}.pdf"));
    pdf.exists().then_some((pdf, okra_side))
}

/// Loads a side: a PDF's text layer page by page, or a text file split at okra's page markers
/// (`[[page 4]]`) or at form feeds.
pub fn load(path: &Path, pdfium: Option<&Pdfium>) -> Result<Side> {
    let label = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext == "pdf" {
        use crate::pipeline::imaging::raster;
        let pdfium = pdfium.context("no PDF library to read the PDF")?;
        let doc = raster::open(pdfium, path)?;
        let mut pages = Vec::new();
        for (i, page) in doc.pages().iter().enumerate() {
            pages.push((format!("sheet {}", i + 1), raster::extract_text(&page)?));
        }
        if pages.iter().all(|(_, t)| t.trim().is_empty()) {
            bail!("{label} has no text layer");
        }
        return Ok(Side {
            label,
            okra: false,
            pages,
        });
    }
    let text = std::fs::read_to_string(path).with_context(|| format!("cannot read {label}"))?;
    if ext == "xml" {
        return Ok(Side {
            label,
            okra: false,
            pages: vec![("xml".into(), xml::text(&text)?)],
        });
    }
    let okra = text.lines().next().is_some_and(|l| l.contains("by okra"));
    // okra's explanatory header comment (it mentions `[[page N]]` itself) is not text.
    let body = match text
        .strip_prefix("<!--")
        .and_then(|t| t.find("-->").map(|e| &t[e + 3..]))
    {
        Some(rest) if okra => rest,
        _ => text.as_str(),
    };
    Ok(Side {
        label,
        okra,
        pages: split_pages(body),
    })
}

/// A text's pages: at okra's `[[page N]]` markers (the text before the first is the front
/// page), else at form feeds, else one page.
fn split_pages(text: &str) -> Vec<(String, String)> {
    let mut pages: Vec<(String, String)> = Vec::new();
    let mut rest = text;
    let mut label = "p. 1".to_string();
    while let Some(i) = rest.find("[[page ") {
        let end = rest[i..].find("]]").map(|e| i + e + 2);
        let Some(end) = end else { break };
        let n = rest[i + 7..end - 2].trim().to_string();
        pages.push((label, rest[..i].to_string()));
        label = format!("p. {n}");
        rest = &rest[end..];
    }
    pages.push((label, rest.to_string()));
    if pages.len() == 1 && text.contains('\x0c') {
        return text
            .split('\x0c')
            .enumerate()
            .map(|(i, p)| (format!("page {}", i + 1), p.to_string()))
            .collect();
    }
    pages.retain(|(_, t)| !t.trim().is_empty());
    pages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_split_at_okra_markers_or_form_feeds() {
        let p = split_pages("front\n[[page 2]] two\n`[[page 3]]` three");
        let labels: Vec<&str> = p.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, ["p. 1", "p. 2", "p. 3"]);
        let p = split_pages("one\x0ctwo");
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].0, "page 2");
    }
}
