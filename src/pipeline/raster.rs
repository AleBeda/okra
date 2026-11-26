//! Page rendering and page inspection with pdfium (pdfium-render; ADR-0012).

use anyhow::{Context, Result};
use image::GrayImage;
use pdfium_render::prelude::*;
use std::path::Path;

/// Binds the pdfium library: next to the executable first (portable bundle, ADR-0023),
/// then the system library search path.
pub fn bind_pdfium() -> Result<Pdfium> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().context("executable has no parent directory")?;
    let bindings = Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(dir))
        .or_else(|_| Pdfium::bind_to_system_library())
        .context("pdfium library not found next to the executable or on the system path")?;
    Ok(Pdfium::new(bindings))
}

pub fn open<'a>(pdfium: &'a Pdfium, path: &Path) -> Result<PdfDocument<'a>> {
    pdfium
        .load_pdf_from_file(path, None)
        .with_context(|| format!("cannot open {}", path.display()))
}

/// Renders a page to 8-bit grayscale at `dpi`. Rendering applies the page's crop box
/// and resamples to square pixels, so scans with non-square pixels come out square.
pub fn render_gray(page: &PdfPage, dpi: u32) -> Result<GrayImage> {
    let width = (page.width().value * dpi as f32 / 72.0).round() as i32;
    let config = PdfRenderConfig::new().set_target_width(width);
    Ok(page.render_with_config(&config)?.as_image()?.to_luma8())
}

/// True if the page shows text (any text object not in invisible render mode),
/// i.e. it is born-digital and must not be OCR'd (ADR-0015).
pub fn has_visible_text(page: &PdfPage) -> bool {
    page.objects().iter().any(|o| shows_text(&o))
}

/// Looks into form XObjects too: born-digital pages often wrap their text in one.
fn shows_text(o: &PdfPageObject) -> bool {
    if let Some(t) = o.as_text_object() {
        return t.render_mode() != PdfPageTextRenderMode::Invisible && !t.text().trim().is_empty();
    }
    o.as_x_object_form_object().is_some_and(|form| {
        form.as_range()
            .filter_map(|i| form.get(i).ok())
            .any(|child| shows_text(&child))
    })
}

/// The page's text as pdfium extracts it (for born-digital pages).
pub fn extract_text(page: &PdfPage) -> Result<String> {
    Ok(page.text()?.all())
}
