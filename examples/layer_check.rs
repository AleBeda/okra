//! How well the invisible text layer lines up with the OCR word boxes, as pdfium (the PDF
//! engine of Chrome and Edge) sees it: per word, the union of pdfium's character boxes
//! against the OCR box, in points: left/right edges against the word box, top/bottom
//! against the line box (every word of a line gets the line's height). Prints median and
//! worst offsets of each edge for the tight and the loose character boxes (positive =
//! pdfium's edge is right of / above the OCR edge).
//!
//! Usage: cargo run --release --example layer_check -- SCAN.pdf [PAGE] [TESSDATA]

use okra::pipeline::layout;
use okra::pipeline::ocr::{OcrEngine, PageText, tesseract::Tesseract};
use okra::pipeline::{DPI, imaging::pdfwrite, imaging::raster};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let input = PathBuf::from(&a[0]);
    let page_no: u32 = a.get(1).map_or(1, |p| p.parse().unwrap());
    let tessdata = a
        .get(2)
        .map_or_else(|| PathBuf::from("target/debug/tessdata"), PathBuf::from);
    let pdfium = raster::bind_pdfium()?;

    // OCR the page and write the layer.
    let text: PageText = {
        let doc = raster::open(&pdfium, &input)?;
        let page = doc.pages().get(page_no as i32 - 1)?;
        let img = raster::render_gray(&page, DPI)?;
        let ocr = Tesseract::new(&tessdata, "eng")?.recognize(&img, DPI)?;
        layout::analyze(&ocr).to_page_text(true)
    };
    let out = std::env::temp_dir().join(format!("okra-layer-check-{}.pdf", std::process::id()));
    pdfwrite::write(
        &input,
        &[pdfwrite::Layer {
            numbers: &[],
            page: page_no,
            text: &text,
            marks: &[],
            masks: &[],
            page_image: None,
            rotate: 0,
            sideways: None,
        }],
        &out,
    )?;

    let doc = raster::open(&pdfium, &out)?;
    let page = doc.pages().get(page_no as i32 - 1)?;
    let page_h = page.height().value;
    let k = 72.0 / DPI as f32;
    let tp = page.text()?;
    let all = tp.chars();
    let chars: Vec<_> = all
        .iter()
        .filter(|c| !c.is_generated().unwrap_or(false))
        .collect();

    // Words in layer order; each word is followed by a space except the last of a line.
    let mut i = 0;
    let mut tight = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let mut loose = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for line in text.paragraphs.iter().flat_map(|p| &p.lines) {
        let line_top = line.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
        let line_bottom = line.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
        for (wi, w) in line.words.iter().enumerate() {
            let n = w.text.encode_utf16().count();
            let word = &chars[i..(i + n).min(chars.len())];
            i += n + usize::from(wi + 1 < line.words.len());
            // OCR box in points (PDF y up).
            let (x0, x1) = (w.x0 * k, w.x1 * k);
            let (top, bottom) = (page_h - line_top * k, page_h - line_bottom * k);
            for (boxes, acc) in [(true, &mut tight), (false, &mut loose)] {
                let rects: Vec<_> = word
                    .iter()
                    .filter_map(|c| {
                        if boxes {
                            c.tight_bounds().ok()
                        } else {
                            c.loose_bounds().ok()
                        }
                    })
                    .collect();
                if rects.is_empty() {
                    continue;
                }
                let l = rects
                    .iter()
                    .map(|r| r.left().value)
                    .fold(f32::MAX, f32::min);
                let r = rects
                    .iter()
                    .map(|r| r.right().value)
                    .fold(f32::MIN, f32::max);
                let t = rects.iter().map(|r| r.top().value).fold(f32::MIN, f32::max);
                let b = rects
                    .iter()
                    .map(|r| r.bottom().value)
                    .fold(f32::MAX, f32::min);
                acc[0].push(l - x0);
                acc[1].push(r - x1);
                acc[2].push(t - top);
                acc[3].push(b - bottom);
            }
        }
    }
    let stats = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        let med = v.get(v.len() / 2).copied().unwrap_or(0.0);
        let worst = v
            .iter()
            .copied()
            .fold(0.0f32, |a, x| if x.abs() > a.abs() { x } else { a });
        format!("median {med:+6.2}  worst {worst:+6.2}")
    };
    println!(
        "{} words; offsets in points (1 pt = 0.35 mm)",
        tight[0].len()
    );
    for (name, acc) in [("tight", &mut tight), ("loose", &mut loose)] {
        for (edge, v) in ["left", "right", "top", "bottom"]
            .iter()
            .zip(acc.iter_mut())
        {
            println!("{name:5} {edge:6} {}", stats(v));
        }
    }
    let _ = std::fs::remove_file(&out);
    Ok(())
}
