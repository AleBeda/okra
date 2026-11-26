//! The per-file OCR pipeline: language → render → OCR → layout → text layer + .txt/.md.

pub mod engines;
pub mod lang;
pub mod layout;
pub mod md;
pub mod ocr;
pub mod pdfwrite;
pub mod raster;
pub mod txt;

use anyhow::Result;
use engines::Engines;
use lang::{Decision, Lang};
use layout::{PageLayout, digital};
use ocr::PageText;
use pdfium_render::prelude::{PdfDocument, PdfPage};
use std::path::Path;
use txt::PageContent;

pub const DPI: u32 = 300;

#[derive(Debug)]
pub struct Summary {
    pub pages: usize,
    pub ocr_pages: usize,
    pub born_digital_pages: usize,
    /// The document's language and why (ADR-0021).
    pub language: Decision,
    /// OCR'd pages read in another language than the document's (1-based page, language).
    pub other_languages: Vec<(usize, Lang)>,
}

enum Page {
    /// OCR'd image-only page: gets a text layer.
    Ocr(PageLayout),
    /// Born-digital page laid out from its own text (ADR-0015): no text layer.
    Digital(PageLayout),
    /// Born-digital page whose text pdfium can't map to characters: raw extraction.
    Extracted(String),
}

/// OCRs `input` and writes `output_pdf` (input plus a text layer on its image-only pages)
/// and the text outputs that are `Some` (plain text, ADR-0006; Markdown, ADR-0024). Pages
/// with visible text are not OCR'd; they're laid out from their own text (ADR-0015).
/// `language`: `None` detects it (ADR-0021) and checks each page's script; `Some` forces
/// it for every page. `progress` is called after each page with (done, total).
pub fn process(
    input: &Path,
    output_pdf: &Path,
    output_txt: Option<&Path>,
    output_md: Option<&Path>,
    engines: &mut Engines,
    language: Option<Lang>,
    mut progress: impl FnMut(usize, usize),
) -> Result<Summary> {
    let pdfium = raster::bind_pdfium()?;
    let doc = raster::open(&pdfium, input)?;
    let total = doc.pages().len() as usize;
    let decision = match language {
        Some(lang) => Decision {
            lang,
            evidence: vec!["set by the user".into()],
        },
        None => detect_language(&doc, input, engines)?,
    };
    let mut other_languages = Vec::new();
    let mut pages = Vec::with_capacity(total);
    for (i, page) in doc.pages().iter().enumerate() {
        pages.push(if raster::has_visible_text(&page) {
            let (glyphs, w, h) = raster::glyphs(&page, DPI)?;
            if glyphs.iter().any(|g| !g.c.is_whitespace()) {
                Page::Digital(layout::analyze(&digital::page_text(&glyphs, w, h)))
            } else {
                Page::Extracted(raster::extract_text(&page)?)
            }
        } else {
            let image = raster::render_gray(&page, DPI)?;
            let lang = match language {
                Some(l) => l,
                None => lang::page_language(decision.lang, i + 1, engines.script(&image, DPI)),
            };
            if lang != decision.lang {
                other_languages.push((i + 1, lang));
            }
            Page::Ocr(layout::analyze(&engines.get(lang)?.recognize(&image, DPI)?))
        });
        progress(i + 1, total);
    }
    let mut laid_out: Vec<Option<&mut PageLayout>> = pages
        .iter_mut()
        .map(|p| match p {
            Page::Ocr(l) | Page::Digital(l) => Some(l),
            Page::Extracted(_) => None,
        })
        .collect();
    layout::reconcile(&mut laid_out);

    let texts: Vec<(u32, PageText)> = pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Page::Ocr(l) => Some((i as u32 + 1, l.to_page_text())),
            Page::Digital(_) | Page::Extracted(_) => None,
        })
        .collect();
    let layers: Vec<(u32, &PageText)> = texts.iter().map(|(n, t)| (*n, t)).collect();
    pdfwrite::write(input, &layers, output_pdf)?;

    let contents: Vec<PageContent> = pages
        .iter()
        .map(|p| match p {
            Page::Ocr(l) | Page::Digital(l) => PageContent::Layout(l),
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
        language: decision,
        other_languages,
    })
}

/// Page 4 (or the last page) is the body page used for the script: page 1 misleads OSD on
/// bilingual front pages (ADR-0021).
const BODY_PAGE: usize = 3;

/// Gathers the inputs of the language decision (ADR-0021) and decides. Only as much as
/// needed: the file name may already name a national office.
pub fn detect_language(doc: &PdfDocument, input: &Path, engines: &mut Engines) -> Result<Decision> {
    let filename = input.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let mut inp = lang::Input {
        filename,
        ..Default::default()
    };
    let decisive = |office: Option<&str>| office.and_then(lang::office_language).is_some();
    if decisive(lang::office_from_filename(filename)) {
        return Ok(lang::decide(&inp));
    }
    let pages = doc.pages();
    let page1 = latin_text(&pages.get(0)?, engines)?;
    inp.page1 = Some(&page1);
    let body = pages.get(BODY_PAGE.min(pages.len() as usize - 1) as i32)?;
    let sample;
    if raster::has_visible_text(&body) {
        sample = raster::extract_text(&body)?;
        inp.body_script = lang::script_of_text(&sample);
    } else {
        let image = raster::render_gray(&body, DPI)?;
        inp.body_script = engines
            .script(&image, DPI)
            .filter(|(_, c)| *c >= lang::MIN_OSD_CONFIDENCE)
            .map(|(s, _)| s);
        sample = if inp.body_script == Some(lang::Script::Latin) {
            plain(&engines.get(Lang::Eng)?.recognize(&image, DPI)?)
        } else {
            String::new()
        };
    }
    inp.sample = Some(&sample);
    Ok(lang::decide(&inp))
}

/// A page's text for the office cues: extracted, or OCR'd with the English model.
fn latin_text(page: &PdfPage, engines: &mut Engines) -> Result<String> {
    if raster::has_visible_text(page) {
        return raster::extract_text(page);
    }
    let image = raster::render_gray(page, DPI)?;
    Ok(plain(&engines.get(Lang::Eng)?.recognize(&image, DPI)?))
}

fn plain(text: &PageText) -> String {
    text.paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n")
}
