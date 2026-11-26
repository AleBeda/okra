//! Page rendering and page inspection with pdfium (pdfium-render; ADR-0012).

use crate::pipeline::layout::digital::Glyph;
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

fn render_config(page: &PdfPage, dpi: u32) -> PdfRenderConfig {
    let width = (page.width().value * dpi as f32 / 72.0).round() as i32;
    PdfRenderConfig::new().set_target_width(width)
}

/// Renders a page to 8-bit grayscale at `dpi`. Rendering applies the page's crop box
/// and resamples to square pixels, so scans with non-square pixels come out square.
pub fn render_gray(page: &PdfPage, dpi: u32) -> Result<GrayImage> {
    Ok(page
        .render_with_config(&render_config(page, dpi))?
        .as_image()?
        .to_luma8())
}

/// The page's visible characters in content order, with boxes in the pixels of the image
/// `render_gray` would produce at `dpi` (crop box and rotation applied), plus that image's
/// size. Invisible text (old OCR layers) is skipped; pdfium's generated spaces and line
/// breaks are kept as word/line separators.
pub fn glyphs(page: &PdfPage, dpi: u32) -> Result<(Vec<Glyph>, u32, u32)> {
    let config = render_config(page, dpi);
    let (w, h) = page.points_to_pixels(page.width(), page.height(), &config)?;
    let (o_x, o_y) = page.points_to_pixels(PdfPoints::ZERO, PdfPoints::ZERO, &config)?;
    let size = ((w - o_x).unsigned_abs(), (h - o_y).unsigned_abs());
    let text = page.text()?;
    let mut out = Vec::new();
    for ch in text.chars().iter() {
        let Some(mut c) = ch.unicode_char() else {
            continue;
        };
        // pdfium reports a hyphen at a line end as U+0002 with the hyphen flag.
        if ch.is_hyphen().unwrap_or(false) {
            c = '-';
        }
        let generated = ch.is_generated().unwrap_or(false);
        if !generated && ch.render_mode().ok() == Some(PdfPageTextRenderMode::Invisible) {
            continue;
        }
        if c.is_whitespace() || c.is_control() {
            out.push(Glyph {
                c,
                x0: 0.0,
                y0: 0.0,
                x1: 0.0,
                y1: 0.0,
            });
            continue;
        }
        let Ok(r) = ch.loose_bounds().map_err(|_| ()).and_then(|r| {
            if r.width().value > 0.0 {
                Ok(r)
            } else {
                Err(())
            }
        }) else {
            // No box (e.g. a line-end hyphen): just right of the previous character.
            if let Some(p) = out.iter().rev().find(|g: &&Glyph| g.x1 > g.x0).cloned() {
                out.push(Glyph {
                    c,
                    x0: p.x1,
                    x1: p.x1 + (p.x1 - p.x0),
                    ..p
                });
            }
            continue;
        };
        let (ax, ay) = page.points_to_pixels(r.left(), r.top(), &config)?;
        let (bx, by) = page.points_to_pixels(r.right(), r.bottom(), &config)?;
        out.push(Glyph {
            c,
            x0: ax.min(bx) as f32,
            y0: ay.min(by) as f32,
            x1: ax.max(bx) as f32,
            y1: ay.max(by) as f32,
        });
    }
    Ok((out, size.0, size.1))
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
