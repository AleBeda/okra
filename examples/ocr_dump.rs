//! Cache Tesseract results for the layout eval harness: OCRs the image-only pages of a PDF
//! and writes `pNNN.tsv` (first line: `#size W H`, then Tesseract's TSV) into OUT_DIR.
//! Pages with visible text are skipped. Existing files are kept.
//! With `--digital`, writes the born-digital pages instead: their words and boxes from the
//! PDF text (`raster::glyphs` + `layout::digital`), in the same format.
//!
//! With `--paddle`, OCRs with PaddleOCR instead (LANG `kor`, `jpn`, `chi_sim`, `chi_tra`;
//! the second argument is then the models directory, default `tests/models`).
//!
//! Usage: cargo run --release --example ocr_dump -- FILE.pdf OUT_DIR [LANG] [TESSDATA|MODELS] [--digital|--paddle]

use okra::pipeline::ocr::{OcrEngine, PageText, paddle::Paddle, tesseract::Tesseract};
use okra::pipeline::{DPI, imaging::dither, imaging::raster, layout::digital};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let digital = all.iter().any(|a| a == "--digital");
    let paddle = all.iter().any(|a| a == "--paddle");
    let args: Vec<String> = all.into_iter().filter(|a| !a.starts_with("--")).collect();
    let [input, out, rest @ ..] = &args[..] else {
        anyhow::bail!("usage: ocr_dump FILE.pdf OUT_DIR [LANG] [TESSDATA] [--digital]");
    };
    let lang = rest.first().map_or("eng", String::as_str);
    let tessdata = rest
        .get(1)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("TESSDATA_PREFIX").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/opt/homebrew/share/tessdata"));
    std::fs::create_dir_all(out)?;
    let mut engine = if digital {
        None
    } else if paddle {
        let models = rest.get(1).map_or("tests/models", String::as_str);
        Some(Engine::Paddle(Box::new(Paddle::new(
            models.as_ref(),
            lang,
            None,
        )?)))
    } else {
        Some(Engine::Tesseract(Tesseract::new(&tessdata, lang)?))
    };
    let pdfium = raster::bind_pdfium()?;
    let doc = raster::open(&pdfium, input.as_ref())?;
    for (i, page) in doc.pages().iter().enumerate() {
        let path = PathBuf::from(out).join(format!("p{:03}.tsv", i + 1));
        if path.exists() || (raster::page_kind(&page) == raster::PageKind::Digital) != digital {
            continue;
        }
        if let Some(engine) = engine.as_mut() {
            let img = raster::render_gray(&page, DPI)?;
            // As the pipeline: dithered pages thickened before OCR (ADR-0038).
            let img = if dither::is_dithered(&img) {
                dither::thicken(&img)
            } else {
                img
            };
            let tsv = match engine {
                Engine::Tesseract(t) => t.tsv(&img, DPI)?,
                Engine::Paddle(p) => to_tsv(&p.recognize(&img, DPI)?),
            };
            std::fs::write(
                &path,
                format!("#size {} {}\n{tsv}", img.width(), img.height()),
            )?;
        } else {
            let (glyphs, w, h) = raster::glyphs(&page, DPI)?;
            let text = digital::page_text(&glyphs, w, h);
            std::fs::write(&path, format!("#size {w} {h}\n{}", to_tsv(&text)))?;
        }
        eprint!("\r{} p{}", input, i + 1);
    }
    eprintln!();
    Ok(())
}

enum Engine {
    Tesseract(Tesseract),
    Paddle(Box<Paddle>),
}

/// `PageText` in Tesseract's TSV layout (word rows only), as `parse_tsv` reads it.
fn to_tsv(page: &PageText) -> String {
    let mut out = String::from(
        "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n",
    );
    for (b, p) in page.paragraphs.iter().enumerate() {
        for (l, line) in p.lines.iter().enumerate() {
            for (i, w) in line.words.iter().enumerate() {
                out += &format!(
                    "5\t1\t{}\t1\t{}\t{}\t{}\t{}\t{}\t{}\t100\t{}\n",
                    b + 1,
                    l + 1,
                    i + 1,
                    w.x0,
                    w.y0,
                    w.x1 - w.x0,
                    w.y1 - w.y0,
                    w.text
                );
            }
        }
    }
    out
}
