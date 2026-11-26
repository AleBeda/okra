//! The per-file OCR pipeline: language → render → OCR → layout → text layer + .txt/.md.

pub mod engines;
pub mod fixups;
pub mod lang;
pub mod layout;
pub mod md;
pub mod ocr;
pub mod pdfwrite;
pub mod raster;
pub mod render;
pub mod txt;

use anyhow::Result;
use engines::Engines;
use lang::{Decision, Lang};
use layout::{PageLayout, digital};
use ocr::PageText;
use render::Render;
use std::path::{Path, PathBuf};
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

/// What `plan` found out about a document: page kinds and its language.
#[derive(Debug, Clone)]
pub struct Plan {
    pub path: PathBuf,
    pub info: render::Info,
    pub language: Decision,
    /// The language was set by the user: every page uses it.
    pub forced: bool,
}

/// One page's result.
#[derive(Debug)]
pub enum Page {
    /// OCR'd image-only page (gets a text layer), with the language it was read in.
    Ocr(PageLayout, Lang),
    /// Born-digital page laid out from its own text (ADR-0015): no text layer.
    Digital(PageLayout),
    /// Born-digital page whose text pdfium can't map to characters: raw extraction.
    Extracted(String),
}

/// Stage 1: page kinds and the document's language (ADR-0021; `language` forces it).
pub fn plan(
    render: &Render,
    path: &Path,
    engines: &mut Engines,
    language: Option<Lang>,
) -> Result<Plan> {
    let info = render.info(path)?;
    anyhow::ensure!(info.pages() > 0, "no pages");
    let decision = match language {
        Some(lang) => Decision {
            lang,
            evidence: vec!["set by the user".into()],
        },
        None => detect_language(render, path, &info, engines)?,
    };
    Ok(Plan {
        path: path.to_path_buf(),
        info,
        language: decision,
        forced: language.is_some(),
    })
}

/// Stage 2: page `index` (0-based): OCR and layout, or layout of its own text.
pub fn page(render: &Render, plan: &Plan, index: usize, engines: &mut Engines) -> Result<Page> {
    let path = &plan.path;
    if plan.info.visible_text[index] {
        let (glyphs, w, h) = render.glyphs(path, index)?;
        return Ok(if glyphs.iter().any(|g| !g.c.is_whitespace()) {
            Page::Digital(layout::analyze(&digital::page_text(&glyphs, w, h)))
        } else {
            Page::Extracted(render.text(path, index)?)
        });
    }
    let image = render.image(path, index)?;
    let lang = if plan.forced {
        plan.language.lang
    } else {
        lang::page_language(plan.language.lang, index + 1, engines.script(&image, DPI))
    };
    let mut text = engines.get(lang)?.recognize(&image, DPI)?;
    fixups::ocr(&mut text);
    Ok(Page::Ocr(layout::analyze(&text), lang))
}

/// Stage 3: the document-level pass (ADR-0017/0019/0027), the PDF with its text layer and
/// the text outputs.
pub fn assemble(
    plan: &Plan,
    mut pages: Vec<Page>,
    output_pdf: &Path,
    output_txt: Option<&Path>,
    output_md: Option<&Path>,
) -> Result<Summary> {
    let mut laid_out: Vec<Option<&mut PageLayout>> = pages
        .iter_mut()
        .map(|p| match p {
            Page::Ocr(l, _) | Page::Digital(l) => Some(l),
            Page::Extracted(_) => None,
        })
        .collect();
    layout::reconcile(&mut laid_out);

    let texts: Vec<(u32, PageText)> = pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Page::Ocr(l, _) => Some((i as u32 + 1, l.to_page_text())),
            Page::Digital(_) | Page::Extracted(_) => None,
        })
        .collect();
    let layers: Vec<(u32, &PageText)> = texts.iter().map(|(n, t)| (*n, t)).collect();
    pdfwrite::write(&plan.path, &layers, output_pdf)?;

    let contents: Vec<PageContent> = pages
        .iter()
        .map(|p| match p {
            Page::Ocr(l, _) | Page::Digital(l) => PageContent::Layout(l),
            Page::Extracted(s) => PageContent::Extracted(s),
        })
        .collect();
    let source = plan.path.file_name().unwrap_or_default().to_string_lossy();
    if let Some(path) = output_txt {
        std::fs::write(path, txt::render(&contents, &source))?;
    }
    if let Some(path) = output_md {
        std::fs::write(path, md::render(&contents, &source))?;
    }
    let other_languages = pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Page::Ocr(_, l) if *l != plan.language.lang => Some((i + 1, *l)),
            _ => None,
        })
        .collect();
    Ok(Summary {
        pages: pages.len(),
        ocr_pages: layers.len(),
        born_digital_pages: pages.len() - layers.len(),
        language: plan.language.clone(),
        other_languages,
    })
}

/// OCRs `input` and writes `output_pdf` (input plus a text layer on its image-only pages)
/// and the text outputs that are `Some` (plain text, ADR-0006; Markdown, ADR-0024): the
/// three stages one after the other. `language`: `None` detects it (ADR-0021) and checks
/// each page's script; `Some` forces it. `progress` is called after each page with (done,
/// total).
#[allow(clippy::too_many_arguments)]
pub fn process(
    render: &Render,
    input: &Path,
    output_pdf: &Path,
    output_txt: Option<&Path>,
    output_md: Option<&Path>,
    engines: &mut Engines,
    language: Option<Lang>,
    mut progress: impl FnMut(usize, usize),
) -> Result<Summary> {
    let plan = plan(render, input, engines, language)?;
    let total = plan.info.pages();
    let mut pages = Vec::with_capacity(total);
    for i in 0..total {
        pages.push(page(render, &plan, i, engines)?);
        progress(i + 1, total);
    }
    let summary = assemble(&plan, pages, output_pdf, output_txt, output_md);
    render.close(input);
    summary
}

/// Page 4 (or the last page) is the body page used for the script: page 1 misleads OSD on
/// bilingual front pages (ADR-0021).
const BODY_PAGE: usize = 3;

/// Gathers the inputs of the language decision (ADR-0021) and decides. Only as much as
/// needed: the file name may already name a national office.
pub fn detect_language(
    render: &Render,
    path: &Path,
    info: &render::Info,
    engines: &mut Engines,
) -> Result<Decision> {
    let filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let mut inp = lang::Input {
        filename,
        ..Default::default()
    };
    let decisive = |office: Option<&str>| office.and_then(lang::office_language).is_some();
    if decisive(lang::office_from_filename(filename)) {
        return Ok(lang::decide(&inp));
    }
    let page1 = if info.visible_text[0] {
        render.text(path, 0)?
    } else {
        plain(
            &engines
                .get(Lang::Eng)?
                .recognize(&render.image(path, 0)?, DPI)?,
        )
    };
    inp.page1 = Some(&page1);
    let body = BODY_PAGE.min(info.pages() - 1);
    let sample;
    if info.visible_text[body] {
        sample = render.text(path, body)?;
        inp.body_script = lang::script_of_text(&sample);
    } else {
        let image = render.image(path, body)?;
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

fn plain(text: &PageText) -> String {
    text.paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n")
}
