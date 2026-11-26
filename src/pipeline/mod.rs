//! The per-file OCR pipeline: render → OCR → layout → text layer + .txt/.md.

pub mod layout;
pub mod md;
pub mod ocr;
pub mod pdfwrite;
pub mod raster;
pub mod txt;

use anyhow::Result;
use layout::PageLayout;
use ocr::{OcrEngine, PageText};
use std::path::Path;
use txt::PageContent;

pub const DPI: u32 = 300;

#[derive(Debug, Default)]
pub struct Summary {
    pub pages: usize,
    pub ocr_pages: usize,
    pub born_digital_pages: usize,
}

enum Page {
    Ocr(PageLayout),
    Extracted(String),
}

/// OCRs `input` and writes `output_pdf` (input plus a text layer on its image-only pages)
/// and the text outputs that are `Some` (plain text, ADR-0006; Markdown, ADR-0024). Pages with visible text are left alone and their text is extracted
/// (ADR-0015). `progress` is called after each page with (done, total).
pub fn process(
    input: &Path,
    output_pdf: &Path,
    output_txt: Option<&Path>,
    output_md: Option<&Path>,
    engine: &mut dyn OcrEngine,
    mut progress: impl FnMut(usize, usize),
) -> Result<Summary> {
    let pdfium = raster::bind_pdfium()?;
    let doc = raster::open(&pdfium, input)?;
    let total = doc.pages().len() as usize;
    let mut pages = Vec::with_capacity(total);
    for (i, page) in doc.pages().iter().enumerate() {
        pages.push(if raster::has_visible_text(&page) {
            Page::Extracted(raster::extract_text(&page)?)
        } else {
            Page::Ocr(layout::analyze(
                &engine.recognize(&raster::render_gray(&page, DPI)?, DPI)?,
            ))
        });
        progress(i + 1, total);
    }
    let mut ocr_pages: Vec<Option<&mut PageLayout>> = pages
        .iter_mut()
        .map(|p| match p {
            Page::Ocr(l) => Some(l),
            Page::Extracted(_) => None,
        })
        .collect();
    layout::reconcile(&mut ocr_pages);

    let texts: Vec<(u32, PageText)> = pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Page::Ocr(l) => Some((i as u32 + 1, l.to_page_text())),
            Page::Extracted(_) => None,
        })
        .collect();
    let layers: Vec<(u32, &PageText)> = texts.iter().map(|(n, t)| (*n, t)).collect();
    pdfwrite::write(input, &layers, output_pdf)?;

    let contents: Vec<PageContent> = pages
        .iter()
        .map(|p| match p {
            Page::Ocr(t) => PageContent::Ocr(t),
            Page::Extracted(s) => PageContent::Extracted(s),
        })
        .collect();
    if let Some(path) = output_txt {
        std::fs::write(path, txt::render(&contents))?;
    }
    if let Some(path) = output_md {
        std::fs::write(path, md::render(&contents))?;
    }

    Ok(Summary {
        pages: total,
        ocr_pages: layers.len(),
        born_digital_pages: total - layers.len(),
    })
}
