//! Trial tool for `repair::subscripts` (PLAN item 12): for each formula-like word OCR read
//! on the given pages, prints the word, every reading of each lowered glyph (digit and
//! confidence per enlargement), what `accept` and `rewrite` make of them, and PaddleOCR's
//! reading of the word (`chi_sim`, which reads Latin too) for comparison. Writes each word's
//! crop as OUT_DIR/pPPP-wNNN.png to check by eye.
//!
//! Usage: cargo run --release --example chem_subscripts -- FILE.pdf OUT_DIR FIRST_PAGE LAST_PAGE

use okra::pipeline::ocr::{OcrEngine, paddle::Paddle, tesseract::Tesseract};
use okra::pipeline::repair::subscripts;
use okra::pipeline::{DPI, imaging::raster};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, out, first, last] = &args[..] else {
        anyhow::bail!("usage: chem_subscripts FILE.pdf OUT_DIR FIRST_PAGE LAST_PAGE");
    };
    let (first, last): (usize, usize) = (first.parse()?, last.parse()?);
    let tessdata = std::env::var_os("TESSDATA_PREFIX")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/opt/homebrew/share/tessdata"));
    let mut tess = Tesseract::new(&tessdata, "eng")?;
    let mut paddle = Paddle::new("tests/models".as_ref(), "chi_sim", None)?;
    std::fs::create_dir_all(out)?;
    let pdfium = raster::bind_pdfium()?;
    let doc = raster::open(&pdfium, input.as_ref())?;
    for (i, page) in doc.pages().iter().enumerate() {
        let p = i + 1;
        if p < first || p > last {
            continue;
        }
        let img = raster::render_gray(&page, DPI)?;
        let text = tess.recognize(&img, DPI)?;
        let words = text
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words);
        for (n, w) in words.filter(|w| subscripts::candidate(&w.text)).enumerate() {
            let (x, y) = (w.x0.max(0.0) as u32, w.y0.max(0.0) as u32);
            let (cw, ch) = ((w.x1 - w.x0) as u32 + 1, (w.y1 - w.y0) as u32 + 1);
            let crop = image::imageops::crop_imm(&img, x, y, cw, ch).to_image();
            crop.save(PathBuf::from(out).join(format!("p{p:03}-w{n:03}.png")))?;
            let mut shown = Vec::new();
            let mut numbers = Some(Vec::new());
            for group in subscripts::lowered_groups(&crop) {
                let mut number = String::new();
                for glyph in group {
                    let reads = subscripts::SCALES
                        .iter()
                        .map(|&k| tess.digit(&subscripts::glyph_image(&crop, glyph, k), DPI))
                        .collect::<anyhow::Result<Vec<_>>>()?;
                    let r: Vec<String> = reads
                        .iter()
                        .map(|r| r.map_or("-".to_string(), |(d, c)| format!("{d}:{c:.0}")))
                        .collect();
                    shown.push(r.join("/"));
                    match subscripts::accept(&reads) {
                        Some(d) => number.push(d),
                        None => numbers = None,
                    }
                }
                if let Some(v) = numbers.as_mut() {
                    v.push(number);
                }
            }
            let fixed = numbers.and_then(|v| subscripts::rewrite(&w.text, &v));
            let pd = paddle.recognize(&crop, DPI)?;
            let pd: Vec<String> = pd
                .paragraphs
                .iter()
                .flat_map(|p| &p.lines)
                .map(|l| l.text())
                .collect();
            println!(
                "p{p:03}-w{n:03}  {:<12} -> {:<12} reads: {:<28} paddle: {}",
                w.text,
                fixed.as_deref().unwrap_or("(unchanged)"),
                shown.join(" "),
                pd.join(" ")
            );
        }
    }
    Ok(())
}
