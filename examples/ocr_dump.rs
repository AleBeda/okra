//! Cache Tesseract results for the layout eval harness: OCRs the image-only pages of a PDF
//! and writes `pNNN.tsv` (first line: `#size W H`, then Tesseract's TSV) into OUT_DIR.
//! Pages with visible text are skipped. Existing files are kept.
//!
//! Usage: cargo run --release --example ocr_dump -- FILE.pdf OUT_DIR [LANG] [TESSDATA]

use okra::pipeline::{DPI, ocr::tesseract::Tesseract, raster};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, out, rest @ ..] = &args[..] else {
        anyhow::bail!("usage: ocr_dump FILE.pdf OUT_DIR [LANG] [TESSDATA]");
    };
    let lang = rest.first().map_or("eng", String::as_str);
    let tessdata = rest
        .get(1)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("TESSDATA_PREFIX").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/opt/homebrew/share/tessdata"));
    std::fs::create_dir_all(out)?;
    let mut engine = Tesseract::new(&tessdata, lang)?;
    let pdfium = raster::bind_pdfium()?;
    let doc = raster::open(&pdfium, input.as_ref())?;
    for (i, page) in doc.pages().iter().enumerate() {
        let path = PathBuf::from(out).join(format!("p{:03}.tsv", i + 1));
        if path.exists() || raster::has_visible_text(&page) {
            continue;
        }
        let img = raster::render_gray(&page, DPI)?;
        let tsv = engine.tsv(&img, DPI)?;
        std::fs::write(
            &path,
            format!("#size {} {}\n{tsv}", img.width(), img.height()),
        )?;
        eprint!("\r{} p{}", input, i + 1);
    }
    eprintln!();
    Ok(())
}
