//! Page rendering and page inspection with pdfium (pdfium-render; ADR-0012).

use crate::pipeline::DPI;
use crate::pipeline::layout::digital::Glyph;
use crate::pipeline::ocr::Style;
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
    // Clipped text inside forms (figures exported as whole pages): checked per character
    // only on pages that have such forms.
    let forms = page.objects().iter().any(|o| {
        o.as_x_object_form_object()
            .is_some_and(|f| f.iter().any(|x| x.as_text_object().is_some()))
    });
    let mut out = Vec::new();
    for ch in text.chars().iter() {
        let font = ch.font_name();
        let Some(mut c) = ch.unicode_char().map(|c| printed(&font, c)) else {
            continue;
        };
        if forms && clipped_away(&ch) {
            continue;
        }
        // pdfium reports a hyphen at a line end as U+0002 with the hyphen flag.
        if ch.is_hyphen().unwrap_or(false) {
            c = '-';
        }
        let generated = ch.is_generated().unwrap_or(false);
        if !generated && ch.render_mode().ok() == Some(PdfPageTextRenderMode::Invisible) {
            continue;
        }
        // Editing marks (edrex's deletion cross) are not text (ADR-0037).
        if ch.fill_color().is_ok_and(|c| is_mark(&c)) {
            continue;
        }
        let angle = ch.angle_degrees().unwrap_or(0.0);
        if c.is_whitespace() || c.is_control() {
            out.push(Glyph {
                c,
                x0: 0.0,
                y0: 0.0,
                x1: 0.0,
                y1: 0.0,
                style: Style::default(),
                angle,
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
        let heavy = matches!(
            ch.font_weight(),
            Some(PdfFontWeight::Weight600 | PdfFontWeight::Weight700Bold)
                | Some(PdfFontWeight::Weight800 | PdfFontWeight::Weight900)
        ) || ch.font_is_bold_reenforced();
        out.push(Glyph {
            c,
            x0: ax.min(bx) as f32,
            y0: ay.min(by) as f32,
            x1: ax.max(bx) as f32,
            y1: ay.max(by) as f32,
            style: Style::from_font(
                ch.scaled_font_size().value,
                &font,
                heavy,
                ch.font_is_fixed_pitch(),
            ),
            angle,
        });
    }
    Ok((out, size.0, size.1))
}

/// The character printed for `c` in `font`: the MathematicalPi symbol fonts of European patents
/// have letters and digits where their signs stand (EP 0 777 732 B1: `5 mg/g/day` for
/// `5 µg/g/day`, `31.90 6 2.8` for `31.90 ± 2.8`), each of the family in its own way. Those
/// seen in the corpus, each checked on the printed page (ADR-0225).
fn printed(font: &str, c: char) -> char {
    let Some((_, family)) = font.split_once("MathematicalPi") else {
        return c;
    };
    match (family, c) {
        ("1", 'm') | (".1075", 'P') => 'µ',
        ("1", '6') | (".1075", '\u{19}') => '±',
        ("1", '3') => '×',
        ("6", '+') => '◦',
        ("6", 'h') => '□',
        ("6", 's') => '○',
        ("-One", '[') => '∅',
        ("-Two", 'ø') => 'ℓ',
        ("-Three", '.') => '≃',
        _ => c,
    }
}

/// Whether a character lies outside the clip of its text object: drawn but not visible.
/// An MDPI paper embeds figures exported as whole Word pages, cropped to the figure by a
/// clip; the rest of the exported page's text is in the PDF but hidden.
fn clipped_away(ch: &PdfPageTextChar) -> bool {
    let (Ok(obj), Ok(r)) = (ch.text_object(), ch.loose_bounds()) else {
        return false;
    };
    let obj = PdfPageObject::Text(obj);
    let Some(clip) = obj.get_clip_path() else {
        return false;
    };
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for path in clip.iter() {
        for seg in path.iter() {
            let (x, y) = (seg.x().value, seg.y().value);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    let (cx, cy) = (
        (r.left().value + r.right().value) / 2.0,
        (r.top().value + r.bottom().value) / 2.0,
    );
    x0 <= x1 && !(x0..=x1).contains(&cx) || y0 <= y1 && !(y0..=y1).contains(&cy)
}

/// The page's thin vector paths — table rules — as boxes (x0, y0, x1, y1) in the pixels of
/// the image `render_gray` would produce at `dpi`, like `glyphs`.
pub fn rules(page: &PdfPage, dpi: u32) -> Result<Vec<[f32; 4]>> {
    let config = render_config(page, dpi);
    let mut out = Vec::new();
    for o in page.objects().iter() {
        if o.object_type() != PdfPageObjectType::Path {
            continue;
        }
        let Ok(b) = PdfPageObjectCommon::bounds(&o) else {
            continue;
        };
        let (w, h) = (b.width().value, b.height().value);
        // Thin in one direction (~1.5 pt), longer in the other.
        if !(w <= 1.5 && h > 2.0 || h <= 1.5 && w > 2.0) {
            continue;
        }
        let (ax, ay) = page.points_to_pixels(b.left(), b.top(), &config)?;
        let (bx, by) = page.points_to_pixels(b.right(), b.bottom(), &config)?;
        out.push([
            ax.min(bx) as f32,
            ay.min(by) as f32,
            ax.max(bx) as f32,
            ay.max(by) as f32,
        ]);
    }
    Ok(out)
}

/// The page's pictures (image objects, those inside forms too) as boxes (x0, y0, x1, y1) in
/// the pixels of the image `render_gray` would produce at `dpi`: formulas set as pictures in
/// born-digital publications (PLAN 53).
pub fn pictures(page: &PdfPage, dpi: u32) -> Result<Vec<[f32; 4]>> {
    let config = render_config(page, dpi);
    let mut out = Vec::new();
    fn walk(o: &PdfPageObject, boxes: &mut Vec<PdfRect>) {
        if let Some(form) = o.as_x_object_form_object() {
            for child in form.as_range().filter_map(|i| form.get(i).ok()) {
                walk(&child, boxes);
            }
        } else if o.object_type() == PdfPageObjectType::Image
            && let Ok(b) = PdfPageObjectCommon::bounds(o)
        {
            boxes.push(b.to_rect());
        }
    }
    let mut boxes = Vec::new();
    for o in page.objects().iter() {
        walk(&o, &mut boxes);
    }
    for b in boxes {
        let (ax, ay) = page.points_to_pixels(b.left(), b.top(), &config)?;
        let (bx, by) = page.points_to_pixels(b.right(), b.bottom(), &config)?;
        out.push([
            ax.min(bx) as f32,
            ay.min(by) as f32,
            ax.max(bx) as f32,
            ay.max(by) as f32,
        ]);
    }
    Ok(out)
}

/// The page's vector drawing as subpaths in pixels at `dpi` (y down), form XObjects
/// included: the input of the vector flowchart reader (`vflow`, ADR-0068).
pub fn paths(page: &PdfPage, dpi: u32) -> Result<Vec<crate::pipeline::content::vflow::VPath>> {
    use crate::pipeline::content::vflow::VPath;
    let config = render_config(page, dpi);
    let mut out = Vec::new();
    // `outer`: the matrices of the forms around the object, innermost first.
    fn walk(
        o: &PdfPageObject,
        outer: &[PdfMatrix],
        page: &PdfPage,
        config: &PdfRenderConfig,
        out: &mut Vec<VPath>,
    ) {
        if let Some(form) = o.as_x_object_form_object() {
            let mut m = Vec::with_capacity(outer.len() + 1);
            if let Ok(fm) = form.matrix() {
                m.push(fm);
            }
            m.extend_from_slice(outer);
            for child in form.as_range().filter_map(|i| form.get(i).ok()) {
                walk(&child, &m, page, config, out);
            }
            return;
        }
        let Some(path) = o.as_path_object() else {
            return;
        };
        let Ok(matrix) = path.matrix() else { return };
        let filled = path.fill_mode().is_ok_and(|m| m != PdfPathFillMode::None);
        let stroked = path.is_stroked().unwrap_or(true);
        let mut cur = VPath {
            pts: Vec::new(),
            closed: false,
            curved: false,
            filled,
            stroked,
        };
        let flush = |cur: &mut VPath, out: &mut Vec<VPath>| {
            if cur.pts.len() >= 2 {
                out.push(cur.clone());
            }
            cur.pts.clear();
            cur.closed = false;
            cur.curved = false;
        };
        for seg in path.segments().transform(matrix).iter() {
            let (mut x, mut y) = seg.point();
            for m in outer {
                (x, y) = m.apply_to_points(x, y);
            }
            let Ok((px, py)) = page.points_to_pixels(x, y, config) else {
                continue;
            };
            let p = (px as f32, py as f32);
            match seg.segment_type() {
                PdfPathSegmentType::MoveTo => {
                    flush(&mut cur, out);
                    cur.pts.push(p);
                }
                PdfPathSegmentType::BezierTo => {
                    cur.curved = true;
                    cur.pts.push(p);
                }
                _ => cur.pts.push(p),
            }
            if seg.is_close() {
                cur.closed = true;
            }
        }
        flush(&mut cur, out);
    }
    for o in page.objects().iter() {
        walk(&o, &[], page, &config, &mut out);
    }
    Ok(out)
}

/// The y of horizontal rules in a scan: rows with a run of ink at least half the image wide
/// (gaps of a few pixels bridged); neighbouring rows are one rule.
pub fn image_rules(img: &GrayImage) -> Vec<f32> {
    let (w, h) = img.dimensions();
    let need = w / 2;
    let mut rows: Vec<u32> = Vec::new();
    let raw = img.as_raw();
    for y in 0..h {
        let row = &raw[(y * w) as usize..((y + 1) * w) as usize];
        // Most rows are far from a rule: skip those with too little ink at all.
        if (row.iter().filter(|&&v| v < 128).count() as u32) < need {
            continue;
        }
        let (mut run, mut best, mut gap) = (0u32, 0u32, 0u32);
        for &v in row {
            if v < 128 {
                run += 1 + gap;
                gap = 0;
                best = best.max(run);
            } else if run > 0 && gap < 4 {
                gap += 1;
            } else {
                run = 0;
                gap = 0;
            }
        }
        if best >= need {
            rows.push(y);
        }
    }
    let mut out: Vec<f32> = Vec::new();
    let mut start: Option<(u32, u32)> = None;
    for y in rows {
        start = match start {
            Some((a, b)) if y <= b + 2 => Some((a, y)),
            Some((a, b)) => {
                out.push((a + b) as f32 / 2.0);
                Some((y, y))
            }
            None => Some((y, y)),
        };
    }
    if let Some((a, b)) = start {
        out.push((a + b) as f32 / 2.0);
    }
    out
}

/// How a page is processed (ADR-0015, ADR-0037).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageKind {
    /// Shows its own text: laid out from that text, not OCR'd.
    Digital,
    /// An image without visible text: OCR'd.
    Scan,
    /// A page-size scan with visible text on top (EP "edrex" pages: a header, and edits
    /// inserted into the scanned lines): the scan is OCR'd without the text, and the text
    /// is merged in from the PDF.
    Overlay,
}

/// A page whose largest image covers at least this share of the page is a scan, whatever
/// text it shows on top.
const SCAN_IMAGE_SHARE: f32 = 0.8;
/// A page with an image covering at least this share and fewer visible characters than
/// `SHEET_MAX_CHARS` is a drawing sheet under a header (born-digital EP: 13–34 characters,
/// images 23–58% of the page): OCR'd like an overlay page, for its labels (ADR-0041).
const SHEET_IMAGE_SHARE: f32 = 0.2;
const SHEET_MAX_CHARS: usize = 200;
/// With no more text than the office's header and a page number, a smaller drawing is enough
/// (EP 1 725 046 B1 Fig. 22: 16 % of the page, EP 3 827 300 B1 Fig. 7).
const HEADER_MAX_CHARS: usize = 60;
const SMALL_DRAWING_SHARE: f32 = 0.05;

pub fn page_kind(page: &PdfPage) -> PageKind {
    let (chars, largest, total) = page_content(page);
    let area = page.width().value * page.height().value;
    kind(chars, largest / area, total / area)
}

/// The rule of `page_kind`, from the visible characters, the largest image's share of the
/// page area and all images' share. A drawing sheet may be several scanned images, one per
/// figure (JP7674683B2: four figures a page, each 12 % of it; text from a word processor,
/// drawings scanned in).
fn kind(chars: usize, image_share: f32, images_share: f32) -> PageKind {
    if chars == 0 {
        PageKind::Scan
    } else if image_share >= SCAN_IMAGE_SHARE
        || (images_share >= SHEET_IMAGE_SHARE && chars < SHEET_MAX_CHARS)
        || (images_share >= SMALL_DRAWING_SHARE && chars < HEADER_MAX_CHARS)
    {
        PageKind::Overlay
    } else {
        PageKind::Digital
    }
}

/// Editing marks drawn in a light purple-blue (edrex: `#c0c0f0`, the double bars at
/// insertions and the cross at deletions): not part of the text, not OCR'd.
pub fn is_mark(c: &PdfColor) -> bool {
    is_mark_rgb(c.red(), c.green(), c.blue())
}

/// `is_mark` on 8-bit RGB components.
pub fn is_mark_rgb(r: u8, g: u8, b: u8) -> bool {
    let (r, g, b) = (r as i32, g as i32, b as i32);
    b >= r + 30 && b >= g + 30 && r >= 100 && g >= 100
}

/// Boxes (left, bottom, right, top, in PDF points) of the page's text objects drawn in
/// the mark colour: edrex's deletion crosses `✗`, which okra redraws as lines so they
/// stay visible but are no text (ADR-0037).
pub fn mark_boxes(page: &PdfPage) -> Vec<[f32; 4]> {
    page.objects()
        .iter()
        .filter(|o| o.as_text_object().is_some() && o.fill_color().is_ok_and(|c| is_mark(&c)))
        .filter_map(|o| o.bounds().ok())
        .map(|b| {
            [
                b.left().value,
                b.bottom().value,
                b.right().value,
                b.top().value,
            ]
        })
        .collect()
}

/// A page's visible text drawn as a 1-bit stencil (ADR-0040): okra replaces an overlay
/// page's own text with these, so it stays visible but is no longer text, and the text
/// layer carries it in reading order.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct TextMask {
    /// Box (left, bottom, right, top) in PDF points.
    pub bbox: [f32; 4],
    pub width: u32,
    pub height: u32,
    /// Rows top to bottom, each padded to whole bytes, most significant bit first; 0 =
    /// ink (PDF image mask with the default decode), 1 = paper.
    pub bits: Vec<u8>,
}

/// Resolution of the text stencils: twice the scan's, so redrawn text stays crisp.
pub const MASK_DPI: u32 = 600;

/// Grey value below which a rendered pixel is ink in a stencil.
const MASK_INK: u8 = 128;

/// Page `index`'s visible text (black type, not edit marks) as stencils, one per text
/// object, rendered at `MASK_DPI` on a private copy of the document with everything else
/// removed.
pub fn text_masks(pdfium: &Pdfium, path: &Path, index: usize) -> Result<Vec<TextMask>> {
    let doc = open(pdfium, path)?;
    let mut page = doc.pages().get(index as i32)?;
    page.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
    // Which objects are visible text, from one text page, before any object is removed.
    let visible: Vec<bool> = {
        let text = page.text().ok();
        page.objects()
            .iter()
            .map(|o| {
                o.as_text_object().is_some_and(|t| {
                    t.render_mode() != PdfPageTextRenderMode::Invisible
                        && !text
                            .as_ref()
                            .map_or_else(|| t.text(), |text| text.for_object(t))
                            .trim()
                            .is_empty()
                })
            })
            .collect()
    };
    let mut boxes = Vec::new();
    let objects = page.objects_mut();
    for i in (0..objects.len()).rev() {
        let Ok(o) = objects.get(i) else { continue };
        let text = visible.get(i).copied().unwrap_or(false);
        let mark = o.fill_color().is_ok_and(|c| is_mark(&c));
        match o.bounds() {
            Ok(b) if text && !mark && b.width().value > 0.5 && b.height().value > 0.5 => boxes
                .push([
                    b.left().value,
                    b.bottom().value,
                    b.right().value,
                    b.top().value,
                ]),
            _ => {
                objects.remove_object_at_index(i)?;
            }
        }
    }
    stencils(&page, &boxes)
}

/// The page as it now is (objects removed) rendered at `MASK_DPI`, cut into a stencil per box
/// (left, bottom, right, top in PDF points).
fn stencils(page: &PdfPage, boxes: &[[f32; 4]]) -> Result<Vec<TextMask>> {
    let img = render_gray(page, MASK_DPI)?;
    let config = render_config(page, MASK_DPI);
    let mut out = Vec::new();
    for &[l, b, r, t] in boxes {
        // A little margin: glyph boxes can be tight.
        let (l, b, r, t) = (l - 0.5, b - 0.5, r + 0.5, t + 0.5);
        let (x0, y0) = page.points_to_pixels(PdfPoints::new(l), PdfPoints::new(t), &config)?;
        let (x1, y1) = page.points_to_pixels(PdfPoints::new(r), PdfPoints::new(b), &config)?;
        let (x0, y0) = (x0.max(0) as u32, y0.max(0) as u32);
        let (x1, y1) = (
            (x1.max(0) as u32).min(img.width()),
            (y1.max(0) as u32).min(img.height()),
        );
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let (w, h) = (x1 - x0, y1 - y0);
        let stride = w.div_ceil(8) as usize;
        let mut bits = vec![0xFFu8; stride * h as usize];
        for y in 0..h {
            for x in 0..w {
                if img.get_pixel(x0 + x, y0 + y).0[0] < MASK_INK {
                    bits[y as usize * stride + (x / 8) as usize] &= !(0x80 >> (x % 8));
                }
            }
        }
        out.push(TextMask {
            bbox: [l, b, r, t],
            width: w,
            height: h,
            bits,
        });
    }
    Ok(out)
}

/// Page `index` of the PDF at `path` rendered without its text objects and editing marks
/// (an overlay page's scan alone), as `render_gray` would. Loads its own copy of the
/// document, as removing objects changes it.
pub fn render_scan_only(pdfium: &Pdfium, path: &Path, index: usize, dpi: u32) -> Result<GrayImage> {
    let doc = open(pdfium, path)?;
    let mut page = doc.pages().get(index as i32)?;
    // Render from the edited object list; don't rewrite the content stream.
    page.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
    let objects = page.objects_mut();
    for i in (0..objects.len()).rev() {
        let Ok(o) = objects.get(i) else { continue };
        let mark = o
            .stroke_color()
            .is_ok_and(|c| is_mark(&c) && o.as_path_object().is_some())
            || o.fill_color().is_ok_and(|c| is_mark(&c));
        if o.as_text_object().is_some() || mark {
            objects.remove_object_at_index(i)?;
        }
    }
    render_gray(&page, dpi)
}

/// Which of the page's objects are printed line numbers (ADR-0107): text objects of digits
/// only whose centre lies in one of `boxes`, the layout's line numbers (pixels at `DPI`,
/// left, top, right, bottom), widened by half a box's height. Text inside form XObjects is
/// not reached (not a top-level object).
fn number_objects(page: &PdfPage, boxes: &[[f32; 4]]) -> Result<Vec<bool>> {
    let config = render_config(page, DPI);
    let text = page.text().ok();
    let mut out = Vec::new();
    for o in page.objects().iter() {
        let hit = (|| {
            let t = o.as_text_object()?;
            let s = text
                .as_ref()
                .map_or_else(|| t.text(), |text| text.for_object(t));
            let s = s.trim();
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let b = o.bounds().ok()?;
            let (x0, y0) = page.points_to_pixels(b.left(), b.top(), &config).ok()?;
            let (x1, y1) = page.points_to_pixels(b.right(), b.bottom(), &config).ok()?;
            let (cx, cy) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
            boxes
                .iter()
                .any(|&[l, t, r, b]| {
                    let m = (b - t) / 2.0;
                    cx >= l - m && cx <= r + m && cy >= t - m && cy <= b + m
                })
                .then_some(())
        })()
        .is_some();
        out.push(hit);
    }
    Ok(out)
}

/// Stencils of the printed line numbers on page `index` (ADR-0107): the text objects
/// `number_objects` finds, drawn alone, as `text_masks` draws an overlay page's text.
pub fn number_masks(
    pdfium: &Pdfium,
    path: &Path,
    index: usize,
    boxes: &[[f32; 4]],
) -> Result<Vec<TextMask>> {
    let doc = open(pdfium, path)?;
    let mut page = doc.pages().get(index as i32)?;
    page.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
    let numbers = number_objects(&page, boxes)?;
    let mut found = Vec::new();
    let objects = page.objects_mut();
    for i in (0..objects.len()).rev() {
        let Ok(o) = objects.get(i) else { continue };
        match o.bounds() {
            Ok(b) if numbers.get(i).copied().unwrap_or(false) => found.push([
                b.left().value,
                b.bottom().value,
                b.right().value,
                b.top().value,
            ]),
            _ => {
                objects.remove_object_at_index(i)?;
            }
        }
    }
    if found.is_empty() {
        return Ok(Vec::new());
    }
    stencils(&page, &found)
}

/// Visible text characters (not whitespace) and the area of the largest image (points²)
/// on the page, form XObjects included (born-digital pages often wrap their text in one).
///
/// One text page for all objects: `PdfPageTextObject::text` builds a new one per call, which
/// made planning take minutes on pages with thousands of small text objects (Phase 9).
pub fn page_content(page: &PdfPage) -> (usize, f32, f32) {
    /// The page's text page, made on the first text object (none for a scan).
    type Lazy<'a> = Option<Option<PdfPageText<'a>>>;
    fn walk<'a>(
        o: &PdfPageObject,
        page: &'a PdfPage,
        text: &mut Lazy<'a>,
        chars: &mut usize,
        image: &mut f32,
        images: &mut f32,
    ) {
        if let Some(t) = o.as_text_object() {
            if t.render_mode() != PdfPageTextRenderMode::Invisible {
                let text = text.get_or_insert_with(|| page.text().ok());
                let s = text
                    .as_ref()
                    .map_or_else(|| t.text(), |text| text.for_object(t));
                *chars += s.chars().filter(|c| !c.is_whitespace()).count();
            }
        } else if o.as_image_object().is_some() {
            if let Ok(b) = o.bounds() {
                *image = image.max(b.width().value * b.height().value);
                *images += b.width().value * b.height().value;
            }
        } else if let Some(form) = o.as_x_object_form_object() {
            for child in form.as_range().filter_map(|i| form.get(i).ok()) {
                walk(&child, page, text, chars, image, images);
            }
        }
    }
    let mut text = None;
    let (mut chars, mut image, mut images) = (0, 0.0, 0.0);
    for o in page.objects().iter() {
        walk(&o, page, &mut text, &mut chars, &mut image, &mut images);
    }
    (chars, image, images)
}

/// The page's words with their boxes (x0, y0, x1, y1) in the pixels of the image
/// `render_gray` would produce at `dpi`, invisible text included: an OCR layer over a scan
/// (a patent office's, or okra's) says where each word it read is (`okra compare`).
pub fn text_words(page: &PdfPage, dpi: u32) -> Result<Vec<(String, [f32; 4])>> {
    let config = render_config(page, dpi);
    let text = page.text()?;
    let mut out: Vec<(String, [f32; 4])> = Vec::new();
    let mut word = String::new();
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let flush = |word: &mut String, b: &mut [f32; 4], out: &mut Vec<(String, [f32; 4])>| {
        if !word.is_empty() && b[2] > b[0] {
            out.push((std::mem::take(word), *b));
        }
        word.clear();
        *b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    };
    for ch in text.chars().iter() {
        let Some(c) = ch.unicode_char().map(|c| printed(&ch.font_name(), c)) else {
            continue;
        };
        if c.is_whitespace() || c.is_control() {
            flush(&mut word, &mut b, &mut out);
            continue;
        }
        // Tight bounds follow the glyph; loose ones add the font's whole ascent and descent
        // (an outline half a line too high), so they are only the fallback.
        let tight = ch
            .tight_bounds()
            .ok()
            .filter(|r| r.width().value > 0.0 && r.height().value > 0.0);
        if let Some(r) = tight.or_else(|| ch.loose_bounds().ok()) {
            let (ax, ay) = page.points_to_pixels(r.left(), r.top(), &config)?;
            let (bx, by) = page.points_to_pixels(r.right(), r.bottom(), &config)?;
            b = [
                b[0].min(ax.min(bx) as f32),
                b[1].min(ay.min(by) as f32),
                b[2].max(ax.max(bx) as f32),
                b[3].max(ay.max(by) as f32),
            ];
        }
        word.push(c);
    }
    flush(&mut word, &mut b, &mut out);
    Ok(out)
}

/// The page's text as pdfium extracts it (for born-digital pages).
pub fn extract_text(page: &PdfPage) -> Result<String> {
    Ok(page.text()?.all())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_of_the_mathematical_pi_fonts() {
        let read = |font: &str, t: &str| t.chars().map(|c| printed(font, c)).collect::<String>();
        assert_eq!(read("BLMNDO+MathematicalPi1", "m63"), "µ±×");
        assert_eq!(read("ENDOMO+MathematicalPi.1075", "P\u{19}"), "µ±");
        assert_eq!(read("LNCIPQ+MathematicalPi6", "+hs"), "◦□○");
        assert_eq!(read("KRXLOQ+ArialMT", "m63P+hs"), "m63P+hs");
    }

    #[test]
    fn page_kinds() {
        assert_eq!(kind(4427, 0.0, 0.0), PageKind::Digital); // EP description page
        assert_eq!(kind(34, 0.58, 0.58), PageKind::Overlay); // EP drawing sheet: header, drawing
        assert_eq!(kind(15, 0.16, 0.16), PageKind::Overlay); // EP sheet with a small drawing
        assert_eq!(kind(15, 0.02, 0.02), PageKind::Digital); // a logo
        assert_eq!(kind(1843, 0.09, 0.09), PageKind::Digital); // EP front page with a small figure
        assert_eq!(kind(900, 0.3, 0.3), PageKind::Digital); // text page with a figure
        assert_eq!(kind(40, 1.0, 1.0), PageKind::Overlay); // edrex: header over a scan
        assert_eq!(kind(1277, 1.0, 1.0), PageKind::Overlay); // edrex page with many edits
        assert_eq!(kind(0, 1.0, 1.0), PageKind::Scan);
        // JP B2 drawing sheet: four scanned figures, 12 % of the page each.
        assert_eq!(kind(60, 0.12, 0.49), PageKind::Overlay);
        assert_eq!(kind(0, 0.0, 0.0), PageKind::Scan); // blank page
    }

    #[test]
    fn edrex_marks_are_recognised_by_colour() {
        assert!(is_mark(&PdfColor::new(192, 192, 240, 255)));
        for c in [(0, 0, 0), (255, 255, 255), (0, 0, 255), (128, 128, 128)] {
            assert!(!is_mark(&PdfColor::new(c.0, c.1, c.2, 255)), "{c:?}");
        }
    }
}
