//! Trial tool for finding chemical structures on scanned pages (PLAN 12): OCRs each page with
//! Tesseract, runs `content::chem::find` and writes OUT_DIR/pPPP.png, the page at 150 dpi with
//! the structures boxed, for pages that have any.
//!
//! Usage: cargo run --release --example chem_probe -- FILE.pdf OUT_DIR [FIRST_PAGE LAST_PAGE]

use image::Rgb;
use okra::pipeline::content::chem;
use okra::pipeline::ocr::{OcrEngine, tesseract::Tesseract};
use okra::pipeline::{DPI, imaging::raster};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (input, out) = match &args[..] {
        [i, o, ..] => (i, o),
        _ => anyhow::bail!("usage: chem_probe FILE.pdf OUT_DIR [FIRST_PAGE LAST_PAGE]"),
    };
    let first: usize = args.get(2).map_or(Ok(1), |s| s.parse())?;
    let last: usize = args.get(3).map_or(Ok(usize::MAX), |s| s.parse())?;
    let tessdata = std::env::var_os("TESSDATA_PREFIX")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/opt/homebrew/share/tessdata"));
    let mut tess = Tesseract::new(&tessdata, "eng")?;
    std::fs::create_dir_all(out)?;
    let pdfium = raster::bind_pdfium()?;
    let doc = raster::open(&pdfium, input.as_ref())?;
    for (i, page) in doc.pages().iter().enumerate() {
        let p = i + 1;
        if p < first || p > last {
            continue;
        }
        let t0 = std::time::Instant::now();
        let img = raster::render_gray(&page, DPI)?;
        let text = tess.recognize(&img, DPI)?;
        let ocr = t0.elapsed();
        let t1 = std::time::Instant::now();
        let found = chem::find(&img, &text);
        let probe = t1.elapsed();
        println!(
            "p{p:03} structures {:>2} {}  ({} ms; OCR {} ms)",
            found.len(),
            found
                .iter()
                .map(|s| format!(
                    "[rings {}+{} {:.0}x{:.0} at {:.0},{:.0}]",
                    s.rings.0,
                    s.rings.1,
                    s.bbox[2] - s.bbox[0],
                    s.bbox[3] - s.bbox[1],
                    s.bbox[0],
                    s.bbox[1]
                ))
                .collect::<Vec<_>>()
                .join(" "),
            probe.as_millis(),
            ocr.as_millis()
        );
        if !found.is_empty() {
            let small = image::imageops::resize(
                &img,
                img.width() / 2,
                img.height() / 2,
                image::imageops::FilterType::Triangle,
            );
            let mut shown = image::DynamicImage::ImageLuma8(small).to_rgb8();
            for s in &found {
                let b = s.bbox.map(|v| (v / 2.0) as u32);
                draw_box(&mut shown, b);
            }
            shown.save(PathBuf::from(out).join(format!("p{p:03}.png")))?;
        }
    }
    Ok(())
}

fn draw_box(img: &mut image::RgbImage, b: [u32; 4]) {
    let red = Rgb([220, 0, 0]);
    let (w, h) = img.dimensions();
    let [x0, y0, x1, y1] = [
        b[0].min(w - 1),
        b[1].min(h - 1),
        b[2].min(w - 1),
        b[3].min(h - 1),
    ];
    for x in x0..=x1 {
        for y in [y0, y1] {
            img.put_pixel(x, y, red);
        }
    }
    for y in y0..=y1 {
        for x in [x0, x1] {
            img.put_pixel(x, y, red);
        }
    }
}
